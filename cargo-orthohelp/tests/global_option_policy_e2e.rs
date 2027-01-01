//! End-to-end proof that the global option glossary rules read a real surface.
//!
//! The unit, property, and behavioural suites build agent contexts by hand. This
//! file closes the last gap: it spawns the shipped `cargo-orthohelp` binary
//! against a fixture root type, reads the `agent-context.json` an agent would
//! consume, and runs the rule group over it.
//!
//! The fixture is what makes the assertions meaningful. Its derive declarations
//! exercise `enum(...)` values, a custom enum without the override, `bool` and
//! `Option<bool>` fields, a `Vec<String>`, and a nested command, so the test
//! observes the whole attribute → IR → agent-context projection rather than a
//! transcription of it.
//!
//! There is one spawn per run. The binary is added to the nextest
//! `orthohelp_cache` group and the nested-build warm-up filter, because it
//! builds the fixture's bridge in the shared `target/orthohelp` directory.

use camino::Utf8PathBuf;
use cap_std::ambient_authority;
use cap_std::fs_utf8::Dir;
use cargo_orthohelp::policy::PolicyInputs;
use cargo_orthohelp::policy::PolicyMode;
use cargo_orthohelp::policy::rules::global_options::check_global_options;
use ortho_config::agent_context::PolicyException;
use ortho_config::{AgentContext, AgentInput};
use serde_json::Value;
use std::error::Error;
use std::io::Read;
use std::process::Command;
use tempfile::TempDir;

mod fixtures;

#[expect(
    dead_code,
    reason = "shared harness exposes more than this target calls"
)]
#[path = "../../ortho_config/tests/documentation_examples/cargo_environment.rs"]
mod cargo_environment;
#[expect(
    dead_code,
    unused_imports,
    reason = "shared harness exposes more than this target calls"
)]
#[path = "../../ortho_config/tests/documentation_examples/process_runner_support.rs"]
mod process_runner;

type TestError = Box<dyn Error + Send + Sync>;

const FIXTURE_PACKAGE: &str = "orthohelp_fixture";
const FIXTURE_ROOT_TYPE: &str = "orthohelp_fixture::GlobalOptionsFixtureConfig";
const ROOT_PATH: &str = "global_options_fixture";
const RENDER_PATH: &str = "global_options_fixture render";

/// The findings the fixture's declarations must produce, in report order.
///
/// Root findings come first because the root path sorts before its child. Each
/// pair is the offending spelling and the canonical usage the finding names.
const ROOT_FINDINGS: [(&str, &str); 6] = [
    ("accessible", "--accessibility auto|on|off"),
    ("colour-policy", "--color auto|always|never"),
    ("diag-json", "--json"),
    ("no-emoji", "--emoji auto|always|never"),
    ("output-format", "--json"),
    ("progress", "--progress auto|always|never"),
];

/// The nested findings the fixture's `render` command must produce.
const NESTED_FINDINGS: [(&str, &str); 2] = [
    ("accessible", "--accessibility auto|on|off"),
    ("no-emoji", "--emoji auto|always|never"),
];

/// The fixture's real agent context drives every contract this rule group has.
///
/// One spawn covers the whole file: the bridge directory is rewritten before
/// each build and a cold build is expensive, so a second spawn would pay for a
/// second build and could collide with the first. The helper functions below
/// only read the context this test obtained.
#[test]
fn fixture_context_drives_every_contract() -> Result<(), TestError> {
    let context = fixture_context()?;

    assert_declares_the_probed_inputs(&context)?;
    assert_enforcing_modes(&context);
    assert_off_mode_is_silent(&context);
    assert_scoped_exception_removes_one(&context);
    assert_conforming_declarations_are_silent(&context);
    Ok(())
}

/// Both enforcing modes report the declared near misses, in path order.
fn assert_enforcing_modes(context: &AgentContext) {
    for mode in [PolicyMode::Warn, PolicyMode::Deny] {
        let report = check_global_options(context, mode, &PolicyInputs::default());
        let observed = observed_findings(&report);

        assert_eq!(
            observed.len(),
            ROOT_FINDINGS.len() + NESTED_FINDINGS.len(),
            "exactly eight findings are expected in {mode} mode, got {observed:#?}"
        );
        assert_eq!(
            observed,
            expected_findings(),
            "the findings should name the fixture's near misses in path order"
        );
        assert!(
            report
                .results
                .iter()
                .all(|finding| finding.severity == expected_severity(mode)),
            "every finding should carry the mode's severity"
        );
    }
}

/// Off mode reports nothing, whatever the fixture declares.
fn assert_off_mode_is_silent(context: &AgentContext) {
    let report = check_global_options(context, PolicyMode::Off, &PolicyInputs::default());

    assert!(
        report.results.is_empty(),
        "off mode should report nothing, got {:#?}",
        report.results
    );
}

/// A scoped exception removes one finding and leaves the other command alone.
fn assert_scoped_exception_removes_one(context: &AgentContext) {
    let mut excepted = context.clone();
    excepted.policy.exceptions.push(PolicyException {
        kind: "flag".to_owned(),
        name: "--no-emoji".to_owned(),
        command_path: Some(RENDER_PATH.to_owned()),
    });

    let report = check_global_options(&excepted, PolicyMode::Deny, &PolicyInputs::default());
    let observed = observed_findings(&report);

    assert_eq!(
        observed.len(),
        ROOT_FINDINGS.len() + NESTED_FINDINGS.len() - 1,
        "the scoped exception should remove one finding, got {observed:#?}"
    );
    assert!(
        !observed
            .iter()
            .any(|finding| finding.command == RENDER_PATH && finding.spelling == "no-emoji"),
        "the excepted spelling should not be reported on its own command"
    );
    assert!(
        observed
            .iter()
            .any(|finding| finding.command == ROOT_PATH && finding.spelling == "no-emoji"),
        "the same spelling elsewhere is not covered by the scoped exception"
    );
}

/// The fixture's conforming declarations stay silent.
///
/// A rule that reported every declaration would pass the near-miss assertions
/// above and fail this one, so each deliberately silent declaration is named.
fn assert_conforming_declarations_are_silent(context: &AgentContext) {
    let report = check_global_options(context, PolicyMode::Deny, &PolicyInputs::default());
    let observed = observed_findings(&report);

    let is_reported = |command: &str, spelling: &str| {
        observed
            .iter()
            .any(|finding| finding.command == command && finding.spelling == spelling)
    };

    for silent in ["locale", "quiet"] {
        assert!(
            !is_reported(ROOT_PATH, silent),
            "the root's canonical `--{silent}` is not a near miss: {observed:#?}"
        );
    }
    for silent in ["color", "columns"] {
        assert!(
            !is_reported(RENDER_PATH, silent),
            "`render --{silent}` carries no evidence for its concept: {observed:#?}"
        );
    }
    assert!(
        !is_reported(RENDER_PATH, "output-format"),
        "`render --output-format png|webp` rules structured output out: {observed:#?}"
    );
}

/// The fixture declares the inputs the rule reads.
///
/// This guard runs on the one context the test obtained, so a fixture that
/// silently stopped declaring a probed option fails with its own message rather
/// than as a puzzling missing finding.
fn assert_declares_the_probed_inputs(context: &AgentContext) -> Result<(), TestError> {
    let root = context
        .commands
        .iter()
        .find(|command| command.path.join(" ") == ROOT_PATH)
        .ok_or("the fixture should declare its root command")?;
    let render = context
        .commands
        .iter()
        .find(|command| command.path.join(" ") == RENDER_PATH)
        .ok_or("the fixture should declare its render command")?;

    assert_declares(root.inputs.as_slice(), "colour-policy", |input| {
        input.value_type.as_deref() == Some("enum")
            && input.enum_values == ["Auto".to_owned(), "Always".to_owned(), "Never".to_owned()]
    });
    assert_declares(root.inputs.as_slice(), "output-format", |input| {
        input.value_type.as_deref() == Some("enum") && input.enum_values == ["json", "yaml"]
    });
    assert_declares(render.inputs.as_slice(), "output-format", |input| {
        input.enum_values == ["png".to_owned(), "webp".to_owned()]
    });
    assert_declares(render.inputs.as_slice(), "color", |input| {
        input.enum_values == ["red".to_owned(), "green".to_owned()]
    });
    Ok(())
}

/// One observed finding, reduced to the fields the test compares.
#[derive(Debug, PartialEq, Eq)]
struct ObservedFinding {
    /// Command path the finding names.
    command: String,
    /// Offending spelling, without dashes.
    spelling: String,
    /// Finding code.
    code: String,
    /// Canonical usage the finding recommends.
    replacement: String,
}

/// Asserts that `inputs` declares `name` and satisfies `check`.
fn assert_declares(inputs: &[AgentInput], name: &str, check: impl Fn(&AgentInput) -> bool) {
    let Some(input) = inputs
        .iter()
        .find(|input| input.long.as_deref() == Some(name))
    else {
        panic!("the fixture should declare `--{name}`");
    };
    assert!(
        check(input),
        "`--{name}` should carry the declaration the rule reads: {input:?}"
    );
}

/// Reads the fixture's agent context through the shipped binary.
fn fixture_context() -> Result<AgentContext, TestError> {
    let (_temp, out_dir) = temp_out_dir()?;
    let document = run_orthohelp(&out_dir)?;
    serde_json::from_value(document).map_err(|error| {
        format!("agent-context.json should decode as an AgentContext: {error}").into()
    })
}

/// Runs the fixture through the agent-context format with closed stdin.
fn run_orthohelp(out_dir: &Utf8PathBuf) -> Result<Value, TestError> {
    let exe = fixtures::cargo_orthohelp_exe()?;
    let workspace_root = fixtures::workspace_root()?;

    // The bridge directory is content-addressed and rewritten before each
    // build, so no two scenarios may overlap. One spawn per test keeps this
    // simple; the mutex is not needed because nextest serialises this binary
    // through the `orthohelp_cache` group.
    let mut command = Command::new(exe.as_str());
    cargo_environment::CargoEnvironment::build().apply(&mut command);
    command
        .current_dir(workspace_root.as_str())
        .arg("orthohelp")
        .arg("--out-dir")
        .arg(out_dir.as_str())
        .arg("--package")
        .arg(FIXTURE_PACKAGE)
        .arg("--root-type")
        .arg(FIXTURE_ROOT_TYPE)
        .arg("--locale")
        .arg("en-US")
        .arg("--format")
        .arg("agent-context");

    let output = process_runner::run_with_policy(
        &mut command,
        process_runner::Operation("run cargo-orthohelp for the global-options fixture"),
        process_runner::Policy::build(),
    )?;
    if !output.status.success() {
        return Err(format!(
            "cargo-orthohelp should succeed, stderr was {:?}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }

    let dir = Dir::open_ambient_dir(out_dir, ambient_authority())?;
    let mut file = dir.open(camino::Utf8Path::new("agent-context.json"))?;
    let mut content = String::new();
    file.read_to_string(&mut content)?;
    Ok(serde_json::from_str(&content)?)
}

/// Creates an output directory and keeps its temporary owner alive.
fn temp_out_dir() -> Result<(TempDir, Utf8PathBuf), TestError> {
    let temp_dir = tempfile::tempdir()?;
    let out_dir = Utf8PathBuf::from_path_buf(temp_dir.path().to_path_buf())
        .map_err(|path| format!("temporary path is not UTF-8: {}", path.display()))?;
    Ok((temp_dir, out_dir))
}

/// Reduces a report to the fields the end-to-end assertions compare.
fn observed_findings(report: &cargo_orthohelp::policy::PolicyReport) -> Vec<ObservedFinding> {
    report
        .results
        .iter()
        .map(|finding| ObservedFinding {
            command: command_of(&finding.message),
            spelling: spelling_of(&finding.message),
            code: finding.code.clone(),
            replacement: finding.replacement.clone().unwrap_or_default(),
        })
        .collect()
}

/// Returns the command path a message names, between the first backticks.
fn command_of(message: &str) -> String {
    message.split('`').nth(1).unwrap_or_default().to_owned()
}

/// Returns the spelling a message names, without its dashes.
fn spelling_of(message: &str) -> String {
    message
        .split("declares `--")
        .nth(1)
        .and_then(|rest| rest.split('`').next())
        .unwrap_or_default()
        .to_owned()
}

/// Builds the expected finding list, root findings first.
fn expected_findings() -> Vec<ObservedFinding> {
    ROOT_FINDINGS
        .iter()
        .map(|(spelling, replacement)| ObservedFinding {
            command: ROOT_PATH.to_owned(),
            spelling: (*spelling).to_owned(),
            code: code_for(spelling),
            replacement: (*replacement).to_owned(),
        })
        .chain(
            NESTED_FINDINGS
                .iter()
                .map(|(spelling, replacement)| ObservedFinding {
                    command: RENDER_PATH.to_owned(),
                    spelling: (*spelling).to_owned(),
                    code: code_for(spelling),
                    replacement: (*replacement).to_owned(),
                }),
        )
        .collect()
}

/// Returns the finding code one spelling produces.
///
/// A canonical name declared boolean is the value rule; every other spelling is
/// a near miss.
fn code_for(spelling: &str) -> String {
    if spelling == "progress" {
        "global_option_value".to_owned()
    } else {
        "global_option_near_miss".to_owned()
    }
}

/// Returns the severity every finding carries in an enforcing mode.
const fn expected_severity(mode: PolicyMode) -> cargo_orthohelp::policy::PolicySeverity {
    match mode {
        PolicyMode::Warn => cargo_orthohelp::policy::PolicySeverity::Warn,
        _ => cargo_orthohelp::policy::PolicySeverity::Deny,
    }
}
