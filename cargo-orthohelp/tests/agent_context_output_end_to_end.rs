//! End-to-end proof that declared structured-output metadata reaches a consumer.
//!
//! The unit and property suites prove the bridge maps declarations correctly;
//! this file closes the last gap by spawning the shipped `cargo-orthohelp`
//! binary as a subprocess with stdin closed and a wall-clock deadline, then
//! reading the two artefacts an agent actually consumes — compact stdout and
//! `agent-context.json`.
//!
//! Both writers are exercised because they are separate calls, so a change that
//! serialized one and not the other would still pass a single-artefact test.
//!
//! Fixture commands divide the contract between them: `greet` declares a
//! capability plus a complete exit-code taxonomy, `admin grant-access` declares
//! a different taxonomy with one class left uncovered, `audit` explicitly
//! refuses JSON, and `version` declares nothing. The refusal and the silence
//! must stay distinguishable on the wire, and a second locale proves that
//! non-localized metadata, including the numeric mapping, does not vary with
//! the human language. The localized IR is read too, because a mapping that
//! reached agent context but not the IR would still be a lost declaration.

mod fixtures;

// Kept in a subdirectory so the module stays below the file-size cap without
// becoming a Cargo integration-test target of its own.
#[path = "agent_context_output_end_to_end/exit_diagnostics.rs"]
mod exit_diagnostics;

#[path = "fixtures/wire_assertions.rs"]
mod wire_assertions;

// Declared here rather than inside `fixtures` so targets that never read
// structured-output metadata do not carry these helpers as dead code.
#[path = "fixtures/output_assertions.rs"]
mod output_assertions;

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

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::ambient_authority;
use cap_std::fs_utf8::Dir;
use serde_json::Value;
use std::error::Error;
use std::io::Read;
use std::process::Command;
use std::sync::{LazyLock, Mutex, PoisonError};
use tempfile::TempDir;

type TestError = Box<dyn Error + Send + Sync>;

const FIXTURE_PACKAGE: &str = "orthohelp_fixture";
const FIXTURE_ROOT_TYPE: &str = "orthohelp_fixture::NestedFixtureConfig";
const AGENT_CONTEXT_FORMAT: &str = "agent-context";

// The bridge directory is content-addressed and rewritten before each build, so
// two scenarios must never overlap. The BDD suite takes the same precaution.
static BRIDGE_BUILD_MUTEX: LazyLock<Mutex<()>> = LazyLock::new(Mutex::default);

/// Both generated artefacts must carry the same declared output block.
#[test]
fn declared_output_metadata_survives_to_both_artefacts() -> Result<(), TestError> {
    let (_temp, out_dir) = temp_out_dir()?;
    let run = run_orthohelp(&out_dir, "en-US", AGENT_CONTEXT_FORMAT)?;

    let stdout: Value = serde_json::from_slice(&run.stdout).map_err(|error| {
        format!(
            "stdout should be one compact JSON document, got {:?}: {error}",
            String::from_utf8_lossy(&run.stdout)
        )
    })?;
    let artefact = read_artefact(&out_dir)?;

    for (origin, document) in [("stdout", &stdout), ("agent-context.json", &artefact)] {
        output_assertions::assert_greet_output(document, origin)?;
        output_assertions::assert_grant_access_output(document, origin)?;
    }

    if stdout != artefact {
        return Err("stdout and agent-context.json should hold the same document".into());
    }
    Ok(())
}

/// The IR and the agent context carry the same declared exit-code mappings.
///
/// The IR is the artefact every other format is rendered from, so a pair that
/// survived the bridge into agent context but was dropped from the localized IR
/// (or vice versa) must fail here. The sibling commands prove each command's
/// declaration stays its own: `version` says nothing, `audit` refuses JSON, and
/// `grant-access` maps code 5 to a different class and leaves one class
/// uncovered.
#[test]
fn ir_and_agent_context_carry_the_same_taxonomy() -> Result<(), TestError> {
    let (_temp, out_dir) = temp_out_dir()?;
    let run = run_orthohelp(&out_dir, "en-US", "ir")?;
    if !run.status.success() {
        return Err(format!(
            "cargo-orthohelp --format ir should succeed, stderr was {:?}",
            String::from_utf8_lossy(&run.stderr)
        )
        .into());
    }
    let ir = read_json_file(&out_dir, Utf8Path::new("ir/en-US.json"))?;
    let version = ir
        .get("ir_version")
        .and_then(Value::as_str)
        .ok_or("ir document should carry a version string")?;
    if version != ortho_config::docs::ORTHO_DOCS_IR_VERSION {
        return Err(format!(
            "ir_version should be {}, got {version}",
            ortho_config::docs::ORTHO_DOCS_IR_VERSION
        )
        .into());
    }
    output_assertions::assert_ir_greet_output(&ir, "ir/en-US.json")?;
    output_assertions::assert_ir_grant_access_output(&ir, "ir/en-US.json")?;

    let (_second_temp, context_dir) = temp_out_dir()?;
    let context_run = run_orthohelp(&context_dir, "en-US", AGENT_CONTEXT_FORMAT)?;
    let context: Value = serde_json::from_slice(&context_run.stdout)?;
    output_assertions::assert_greet_output(&context, "agent-context stdout")?;
    output_assertions::assert_grant_access_output(&context, "agent-context stdout")?;
    Ok(())
}

/// A refusal stays declared while silence stays silent.
#[test]
fn refusal_and_silence_stay_distinguishable() -> Result<(), TestError> {
    let (_temp, out_dir) = temp_out_dir()?;
    let run = run_orthohelp(&out_dir, "en-US", AGENT_CONTEXT_FORMAT)?;
    let stdout: Value = serde_json::from_slice(&run.stdout)?;

    output_assertions::assert_audit_refusal(&stdout, "stdout")?;
    output_assertions::assert_version_silence(&stdout, "stdout")
}

/// Output metadata does not vary with the locale an agent asks for.
///
/// The declarations are not localized text, so a run in another language must
/// produce the same block. Comparing two independent runs also proves the
/// metadata survives localization rather than only the unlocalized path.
#[test]
fn output_metadata_is_locale_independent() -> Result<(), TestError> {
    let mut documents: Vec<(String, Value)> = Vec::new();
    for locale in ["en-US", "fr-FR"] {
        let (_temp, out_dir) = temp_out_dir()?;
        let run = run_orthohelp(&out_dir, locale, AGENT_CONTEXT_FORMAT)?;
        let stdout: Value = serde_json::from_slice(&run.stdout)?;
        let origin = format!("{locale} stdout");
        output_assertions::assert_greet_output(&stdout, &origin)?;
        output_assertions::assert_grant_access_output(&stdout, &origin)?;

        let ir_run = run_orthohelp(&out_dir, locale, "ir")?;
        if !ir_run.status.success() {
            return Err(format!(
                "cargo-orthohelp --format ir for {locale} should succeed, stderr was {:?}",
                String::from_utf8_lossy(&ir_run.stderr)
            )
            .into());
        }
        let ir = read_json_file(&out_dir, Utf8Path::new(&format!("ir/{locale}.json")))?;
        let ir_origin = format!("{locale} ir");
        output_assertions::assert_ir_greet_output(&ir, &ir_origin)?;
        output_assertions::assert_ir_grant_access_output(&ir, &ir_origin)?;
        documents.push((locale.to_owned(), stdout));
    }

    let [first, second] = documents.as_slice() else {
        return Err("expected one document per locale".into());
    };
    // Compare the declared output blocks rather than the whole document:
    // human-language strings elsewhere differ by locale by design, while the
    // non-localized taxonomy must stay identical.
    let first_outputs = output_blocks(&first.1)?;
    let second_outputs = output_blocks(&second.1)?;
    if first_outputs != second_outputs {
        return Err(format!(
            "declared output blocks should not vary with locale: {} vs {}",
            first.0, second.0
        )
        .into());
    }
    Ok(())
}

/// Extracts every command's declared `output` block keyed by command path.
fn output_blocks(document: &Value) -> Result<Vec<(String, Value)>, TestError> {
    let commands = document
        .get("commands")
        .and_then(Value::as_array)
        .ok_or("agent context should carry a commands array")?;
    let mut blocks = Vec::new();
    for command in commands {
        let path = command
            .get("path")
            .and_then(Value::as_array)
            .map(|segments| {
                segments
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let output = command.get("output").cloned().unwrap_or(Value::Null);
        blocks.push((path, output));
    }
    Ok(blocks)
}

/// Runs the fixture through the agent-context format with closed stdin.
///
/// The shared runner closes stdin and enforces a deadline, so a generator that
/// waited for input or hung would be reported as such rather than stalling the
/// suite until the harness gives up.
fn run_orthohelp(
    out_dir: &Utf8PathBuf,
    locale: &str,
    format: &str,
) -> Result<std::process::Output, TestError> {
    let exe = fixtures::cargo_orthohelp_exe()?;
    let workspace_root = fixtures::workspace_root()?;
    let _bridge_build_guard = BRIDGE_BUILD_MUTEX
        .lock()
        .unwrap_or_else(PoisonError::into_inner);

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
        .arg(locale)
        .arg("--format")
        .arg(format);

    let output = process_runner::run_with_policy(
        &mut command,
        process_runner::Operation("run cargo-orthohelp agent-context"),
        process_runner::Policy::build(),
    )?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(format!(
            "cargo-orthohelp should succeed, stderr was {:?}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
    }
}

/// Reads and parses the generated `agent-context.json` artefact.
fn read_artefact(out_dir: &Utf8PathBuf) -> Result<Value, TestError> {
    read_json_file(out_dir, Utf8Path::new("agent-context.json"))
}

/// Reads and parses one generated JSON artefact through a capability directory.
fn read_json_file(out_dir: &Utf8PathBuf, relative: &Utf8Path) -> Result<Value, TestError> {
    let dir = Dir::open_ambient_dir(out_dir, ambient_authority())?;
    let mut file = dir.open(relative)?;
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
