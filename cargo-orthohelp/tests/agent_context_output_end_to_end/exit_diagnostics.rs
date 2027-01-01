//! Scripted-child evidence for observed failure diagnostics.
//!
//! The end-to-end fixture child writes fixed records to standard error and
//! exits with an observed status, without a Cargo build in the child. The test
//! establishes that observation is complete before consulting the public rule.

use std::process::Command;
use std::time::Duration;

use camino::Utf8Path;
use cargo_orthohelp::diagnostic_records::parse_record;
use cargo_orthohelp::policy::PolicyMode;
use cargo_orthohelp::policy::rules::exit_codes::DiagnosticRecord;
use cargo_orthohelp::policy::rules::exit_codes::check_json_diagnostics;

use super::{
    AGENT_CONTEXT_FORMAT, TestError, cargo_environment, fixtures, process_runner, run_orthohelp,
    temp_out_dir,
};

/// The complete observation of one scripted child invocation.
struct ObservedChild {
    /// Normal exit status reported by the operating system.
    status: Option<i32>,
    /// Non-empty standard-error lines read as raw failure records.
    records: Vec<Vec<u8>>,
}

impl ObservedChild {
    /// Translates the captured lines into typed records for the public rule.
    fn typed(&self) -> Vec<DiagnosticRecord> {
        self.records
            .iter()
            .map(|bytes| parse_record(bytes))
            .collect()
    }
}

/// A checked-in child launcher shared by both observations.
struct ScriptedChild<'a> {
    /// Interpreter executable that runs the script without a Cargo build.
    python: &'a str,
    /// Workspace root used as both the working directory and path anchor.
    workspace_root: &'a Utf8Path,
    /// Checked-in fixture script that writes the requested records.
    script: &'a Utf8Path,
}

impl ScriptedChild<'_> {
    /// Runs the child with closed stdin and verifies the observation is whole.
    fn observe(&self, status: &str, records: &[&str]) -> Result<ObservedChild, TestError> {
        let mut command = Command::new(self.python);
        cargo_environment::CargoEnvironment::build().apply(&mut command);
        command
            .current_dir(self.workspace_root.as_str())
            .arg(self.script.as_str())
            .arg(status)
            .args(records);
        let output = process_runner::run_with_policy(
            &mut command,
            process_runner::Operation("run scripted failure diagnostic child"),
            process_runner::Policy::new(
                "diagnostic child",
                Duration::from_secs(60),
                Duration::from_secs(2),
                64 * 1024,
            ),
        )?;
        require(
            output.stdout.is_empty(),
            format!(
                "the scripted child should leave stdout empty: {:?}",
                String::from_utf8_lossy(&output.stdout)
            ),
        )?;
        let observed = stderr_records(&output)?;
        require(
            observed.len() == records.len(),
            format!(
                "the observation should contain exactly {} scripted records, got {}",
                records.len(),
                observed.len()
            ),
        )?;
        let expected_status = status.parse::<i32>().ok();
        require(
            output.status.code() == expected_status,
            format!(
                "the observed status should be {expected_status:?}, got {:?}",
                output.status.code()
            ),
        )?;
        Ok(ObservedChild {
            status: output.status.code(),
            records: observed,
        })
    }
}

/// Returns an error with `message` when `condition` is false.
fn require(condition: bool, message: impl Into<String>) -> Result<(), TestError> {
    if condition {
        Ok(())
    } else {
        let text: String = message.into();
        Err(TestError::from(text))
    }
}

/// A scripted child supplies fixed failure records and an observed status.
///
/// The child is an ordinary Python script invoked directly, so no Cargo build
/// happens in it. The parent requires the complete observation before
/// consulting the rule: empty standard output, the exact record count and the
/// observed process status. Feeding those values into the public rule proves a
/// consumer can check a real failure. A checker reading only the first record
/// or comparing only class names fails the second case, whose bad record has
/// the right class but the wrong code.
#[test]
fn observed_failure_diagnostics_match_the_generated_taxonomy() -> Result<(), TestError> {
    let (_temp, out_dir) = temp_out_dir()?;
    let generated = run_orthohelp(&out_dir, "en-US", AGENT_CONTEXT_FORMAT)?;
    let context: ortho_config::AgentContext = serde_json::from_slice(&generated.stdout)?;
    let greet = context
        .commands
        .iter()
        .find(|command| command.path.join(" ") == "nested_fixture greet")
        .ok_or("the generated context should contain nested_fixture greet")?;

    let workspace_root = fixtures::workspace_root()?;
    let script = workspace_root.join("cargo-orthohelp/tests/fixtures/exit_diagnostics_child.py");
    let child = ScriptedChild {
        python: if cfg!(windows) { "python" } else { "python3" },
        workspace_root: workspace_root.as_path(),
        script: script.as_path(),
    };

    let valid_record = r#"{"class":"external_tool_failure","code":5}"#;
    let valid = child.observe("5", &[valid_record])?;
    let clean = check_json_diagnostics(greet, valid.status, &valid.typed(), PolicyMode::Deny);
    require(
        clean.results.is_empty(),
        format!(
            "a matching failure record should be clean, got {:#?}",
            clean.results
        ),
    )?;

    let wrong_code = r#"{"class":"external_tool_failure","code":2}"#;
    let failing = child.observe("5", &[valid_record, wrong_code])?;
    let report = check_json_diagnostics(greet, failing.status, &failing.typed(), PolicyMode::Deny);
    require(
        report.summary.deny == 1,
        format!(
            "exactly one deny finding is expected, got {:#?}",
            report.results
        ),
    )?;
    let finding = report
        .results
        .first()
        .ok_or("the failing observation should produce a finding")?;
    require(
        finding.code == "json_diagnostic_mismatch",
        format!(
            "the wrong-code second record should be a mismatch, got {:?}",
            finding.code
        ),
    )?;
    require(
        finding.message.contains("failure record 2"),
        format!(
            "the finding should name record index 2: {}",
            finding.message
        ),
    )?;
    Ok(())
}

/// Splits captured standard error into the raw record lines the child wrote.
fn stderr_records(output: &std::process::Output) -> Result<Vec<Vec<u8>>, TestError> {
    let text = std::str::from_utf8(&output.stderr)
        .map_err(|error| format!("child stderr should be UTF-8: {error}"))?;
    Ok(text
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.as_bytes().to_vec())
        .collect())
}
