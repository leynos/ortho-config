//! End-to-end proof that the vocabulary rules see the real derive pipeline.
//!
//! The unit and property suites build agent contexts by hand, so they assume
//! the bridge records subcommand names, long flags, and declared `enum(...)`
//! values as the rules expect. This file closes that gap: it spawns the shipped
//! `cargo-orthohelp` binary once, parses the `agent-context.json` it writes into
//! an [`AgentContext`], and runs the public rule over that value in every mode.
//!
//! One spawn is enough. The rule is a pure function of the parsed context, so
//! the three modes and the exception case are all evaluated against the same
//! document; a second subprocess would pay for another bridge build without
//! observing anything new. The binary is a new target and is registered in the
//! `orthohelp_cache` nextest group, which serializes it against every other
//! bridge user.
//!
//! The fixture declares the off-policy spellings deliberately, including the
//! capitalized `enum(Json, Yaml)` override, so the case-insensitive value
//! comparison is proved through the derive rather than in a hand-built fixture.

mod fixtures;

// The shared harness serves the documentation-example suites as well, so it
// exposes more than this file calls. Expect only the dead-code noise that comes
// with that sharing; the modules' own suites still exercise the remaining
// surface, and `-D warnings` would otherwise reject this target.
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

use std::process::Command;

use anyhow::{Context as _, Result, ensure};
use camino::Utf8PathBuf;
use cap_std::ambient_authority;
use cap_std::fs_utf8::Dir;
use cargo_orthohelp::policy::rules::vocabulary::check_vocabulary;
use cargo_orthohelp::policy::{PolicyInputs, PolicyMode, PolicySeverity};
use ortho_config::AgentContext;
use ortho_config::agent_context::PolicyException;
use serde_json::Value;
use std::io::Read;
use tempfile::TempDir;

const FIXTURE_PACKAGE: &str = "orthohelp_fixture";
const AGENT_CONTEXT_FORMAT: &str = "agent-context";

/// The `--root-type` argument the fixture is generated with.
///
/// It names the module path of the root struct, not a value.
const ROOT_TYPE: &str = "orthohelp_fixture::vocabulary::VocabularyFixtureConfig";

/// Runs the shipped binary once and checks every mode and exception case.
///
/// One spawn covers all four evaluations. The rule is a pure function of the
/// parsed context, so warn, deny, off, and the scoped-exception case run on one
/// document; a second subprocess would pay for another bridge build and, worse,
/// race the same content-addressed build directory from two test threads.
#[test]
fn the_real_agent_context_reports_the_off_policy_spellings() -> Result<()> {
    let (_temp, out_dir) = temp_out_dir()?;
    run_orthohelp(&out_dir)?;
    let context = read_context(&out_dir)?;

    assert_enforcing_modes(&context)?;
    assert_output_is_left_alone(&context)?;
    assert_text_values_are_left_alone(&context)?;
    assert_scoped_exception_removes_only_its_finding(context)
}

/// Warn and deny report the same five findings with different severities.
fn assert_enforcing_modes(context: &AgentContext) -> Result<()> {
    let warn = check_vocabulary(context, PolicyMode::Warn, &PolicyInputs::default());
    ensure!(
        warn.results.len() == 5 && warn.summary.warn == 5,
        "the fixture must report the two verbs and the three flags, got {:#?}",
        warn.results
    );
    ensure!(
        warn.results
            .iter()
            .all(|finding| finding.severity == PolicySeverity::Warn),
        "warn mode must label every finding a warning"
    );
    ensure!(
        replacements_of(&warn) == ["--force", "--json", "--json", "get", "list"],
        "every replacement must be the canonical spelling"
    );

    let deny = check_vocabulary(context, PolicyMode::Deny, &PolicyInputs::default());
    ensure!(
        deny.summary.deny == 5,
        "deny mode must count all five findings as failures"
    );
    ensure!(
        deny.results.len() == warn.results.len(),
        "only the severity differs between the enforcing modes"
    );

    let off = check_vocabulary(context, PolicyMode::Off, &PolicyInputs::default());
    ensure!(off.results.is_empty(), "off mode must report nothing");
    Ok(())
}

/// A path-typed `--output` is a declared option with no enumerated value.
fn assert_output_is_left_alone(context: &AgentContext) -> Result<()> {
    let export = context
        .commands
        .iter()
        .find(|command| command.path.last().is_some_and(|name| name == "export"))
        .context("the fixture must expose an export command")?;
    let path_output = export
        .inputs
        .iter()
        .find(|input| input.long.as_deref() == Some("output"))
        .context("export must declare --output")?;
    ensure!(path_output.enum_values.is_empty(), "a path has no choices");

    let info = context
        .commands
        .iter()
        .find(|command| command.path.last().is_some_and(|name| name == "info"))
        .context("the fixture must expose info")?;
    let output = info
        .inputs
        .iter()
        .find(|input| input.long.as_deref() == Some("output"))
        .context("info must declare --output")?;
    ensure!(
        output.value_type.as_deref() == Some("enum") && output.enum_values == ["json", "yaml"],
        "info must publish the parser's canonical names, got {output:?}"
    );

    let report = check_vocabulary(context, PolicyMode::Deny, &PolicyInputs::default());
    let mut findings = report
        .results
        .iter()
        .filter(|finding| finding.message.contains("--output"));
    let finding = findings.next().context("missing --output advice")?;
    let info_path = info.path.join(" ");
    ensure!(
        finding.message.contains(&format!("`{info_path}`"))
            && finding.replacement.as_deref() == Some("--json")
            && findings.next().is_none(),
        "only info --output should earn JSON advice, got {:#?}",
        report.results
    );
    ensure!(
        report.version == "1" && context.schema_version == "1",
        "the report and agent schemas must remain at version 1"
    );
    Ok(())
}

/// A `--format` declaring only domain values earns no advice.
fn assert_text_values_are_left_alone(context: &AgentContext) -> Result<()> {
    let export = context
        .commands
        .iter()
        .find(|command| command.path.last().is_some_and(|name| name == "export"))
        .context("the fixture must expose an export command")?;
    let format = export
        .inputs
        .iter()
        .find(|input| input.long.as_deref() == Some("format"))
        .context("the fixture must declare `--format`")?;

    // The fixture declares `Json` and `Yaml`; the rule must fire on `Json`
    // through the case-insensitive comparison, and only once, however many
    // values the option accepts.
    // The exact spellings matter: `json` in lower case would still satisfy a
    // case-insensitive search, and the test would then pass even if the bridge
    // had lowercased the declaration or the rule had regressed to an exact
    // comparison.
    ensure!(
        format.enum_values == ["Json", "Yaml"],
        "the fixture must declare exactly `Json` and `Yaml`, got {:?}",
        format.enum_values
    );
    let report = check_vocabulary(context, PolicyMode::Deny, &PolicyInputs::default());
    let format_findings = report
        .results
        .iter()
        .filter(|finding| finding.message.contains("--format"))
        .count();
    ensure!(
        format_findings == 1,
        "one input earns one finding however many values declare `json`"
    );
    Ok(())
}

/// A scoped wire exception removes exactly the finding on its own path.
fn assert_scoped_exception_removes_only_its_finding(mut context: AgentContext) -> Result<()> {
    // Copy the path from the generated context, as the users' guide instructs:
    // a scope must equal the command's space-joined path exactly, and the root
    // segment is the fixture's binary name.
    let info_path = context
        .commands
        .iter()
        .find(|command| command.path.last().is_some_and(|name| name == "info"))
        .map(|command| command.path.join(" "))
        .context("the fixture must expose an info command")?;
    context.policy.exceptions.push(PolicyException {
        kind: "verb".to_owned(),
        name: "info".to_owned(),
        command_path: Some(info_path),
    });

    let report = check_vocabulary(&context, PolicyMode::Deny, &PolicyInputs::default());
    ensure!(
        report.results.len() == 4,
        "the exception must remove exactly the `info` finding, got {:#?}",
        report.results
    );
    ensure!(
        !report
            .results
            .iter()
            .any(|finding| finding.replacement.as_deref() == Some("get")),
        "the excused verb must not be reported"
    );
    ensure!(
        report
            .results
            .iter()
            .any(|finding| finding.replacement.as_deref() == Some("list")),
        "the unexcused verb must still be reported"
    );
    Ok(())
}

/// Runs the fixture through the agent-context format with closed stdin.
///
/// The generated binary is invoked directly with only its own environment
/// configured; the parent process's environment is untouched.
fn run_orthohelp(out_dir: &Utf8PathBuf) -> Result<()> {
    // The shared loaders return a boxed error, which `anyhow` cannot absorb
    // through `?` because `dyn Error` is unsized; flatten it here.
    let exe = fixtures::cargo_orthohelp_exe().map_err(|error| anyhow::anyhow!("{error}"))?;
    let workspace_root = fixtures::workspace_root().map_err(|error| anyhow::anyhow!("{error}"))?;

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
        .arg(ROOT_TYPE)
        .arg("--locale")
        .arg("en-US")
        .arg("--format")
        .arg(AGENT_CONTEXT_FORMAT);

    let output = process_runner::run_with_policy(
        &mut command,
        process_runner::Operation("run cargo-orthohelp agent-context"),
        process_runner::Policy::build(),
    )?;
    if output.status.success() {
        Ok(())
    } else {
        Err(anyhow::anyhow!(
            "cargo-orthohelp should succeed\n--- stdout ---\n{}\n--- stderr ---\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

/// Reads and parses the generated `agent-context.json` artefact.
fn read_context(out_dir: &Utf8PathBuf) -> Result<AgentContext> {
    let dir = Dir::open_ambient_dir(out_dir, ambient_authority())?;
    let mut file = dir.open(camino::Utf8Path::new("agent-context.json"))?;
    let mut content = String::new();
    file.read_to_string(&mut content)?;
    let document: Value = serde_json::from_str(&content)?;
    Ok(serde_json::from_value(document)?)
}

/// Returns the report's replacements, sorted for a stable comparison.
fn replacements_of(report: &cargo_orthohelp::policy::PolicyReport) -> Vec<String> {
    let mut replacements = report
        .results
        .iter()
        .filter_map(|finding| finding.replacement.clone())
        .collect::<Vec<_>>();
    replacements.sort();
    replacements
}

/// Creates an output directory and keeps its temporary owner alive.
fn temp_out_dir() -> Result<(TempDir, Utf8PathBuf)> {
    let temp_dir = tempfile::tempdir()?;
    let out_dir = Utf8PathBuf::from_path_buf(temp_dir.path().to_path_buf())
        .map_err(|path| anyhow::anyhow!("temporary path is not UTF-8: {}", path.display()))?;
    Ok((temp_dir, out_dir))
}
