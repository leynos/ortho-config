//! Integration contracts for emitted agent-native policy-report JSON.
//!
//! These tests invoke the compiled binary, validate captured stdout
//! independently from unit-level report construction and snapshots, and check
//! that the retained artefact contains the same report. Each case also pins
//! the documented process status: `0` when the check completes, deny findings
//! included, and `1` for a deny-mode violation.

mod fixtures;

#[path = "fixtures/policy_levels.rs"]
mod policy_levels;

#[path = "../../ortho_config/tests/documentation_examples/mod.rs"]
mod documentation_examples;

#[path = "policy_report_contract/rule_levels_support.rs"]
mod rule_levels_support;

#[path = "policy_report_contract/rule_levels.rs"]
mod rule_levels;
#[path = "policy_report_contract/rule_levels_snapshots.rs"]
mod rule_levels_snapshots;

use camino::Utf8PathBuf;
use cap_std::ambient_authority;
use cap_std::fs_utf8::Dir;
use rstest::rstest;
use serde_json::Value;
use std::error::Error;
use std::process::{Command, Output};
use tempfile::TempDir;

type TestResult<T = ()> = Result<T, Box<dyn Error + Send + Sync>>;

const EXPECTED_SCHEMA_VERSION: &str = "1";
const WARN_RULE_ID: &str = "agent-native.config.redundant-exception";
const WARN_CODE: &str = "redundant_exception";
const DENY_RULE_ID: &str = "agent-native.config.malformed-exception";
const DENY_CODE: &str = "malformed_exception";

/// Process status for a run that finished and wrote its report, deny or not.
const EXIT_SUCCESS: i32 = 0;

/// Process status shared by every runtime failure, including policy denial.
const EXIT_FAILURE: i32 = 1;

#[derive(Debug, Clone, Copy)]
struct PolicyCase {
    mode: &'static str,
    package: &'static str,
    format: Option<&'static str>,
    /// The documented process status this invocation must produce.
    expected_status: i32,
    finding: Option<Finding>,
    summary: SummaryCounts,
}

#[derive(Debug, Clone, Copy)]
struct Finding {
    rule_id: &'static str,
    code: &'static str,
    severity: &'static str,
}

#[derive(Debug, Clone, Copy)]
struct SummaryCounts {
    off: usize,
    warn: usize,
    deny: usize,
    total: usize,
}

#[rstest]
#[case::warn_clean(PolicyCase {
    mode: "warn",
    package: "orthohelp_fixture",
    format: None,
    expected_status: EXIT_SUCCESS,
    finding: None,
    summary: SummaryCounts { off: 0, warn: 0, deny: 0, total: 0 },
})]
#[case::warn_finding(PolicyCase {
    mode: "warn",
    package: "orthohelp_policy_warn_fixture",
    format: None,
    expected_status: EXIT_SUCCESS,
    finding: Some(Finding { rule_id: WARN_RULE_ID, code: WARN_CODE, severity: "warn" }),
    summary: SummaryCounts { off: 0, warn: 1, deny: 0, total: 1 },
})]
#[case::deny_clean(PolicyCase {
    mode: "deny",
    package: "orthohelp_fixture",
    format: None,
    expected_status: EXIT_SUCCESS,
    finding: None,
    summary: SummaryCounts { off: 0, warn: 0, deny: 0, total: 0 },
})]
#[case::deny_finding(PolicyCase {
    mode: "deny",
    package: "orthohelp_policy_deny_fixture",
    format: None,
    expected_status: EXIT_FAILURE,
    finding: Some(Finding { rule_id: DENY_RULE_ID, code: DENY_CODE, severity: "deny" }),
    summary: SummaryCounts { off: 0, warn: 0, deny: 1, total: 1 },
})]
#[case::off_suppresses_findings(PolicyCase {
    mode: "off",
    package: "orthohelp_policy_off_fixture",
    format: None,
    expected_status: EXIT_SUCCESS,
    finding: None,
    summary: SummaryCounts { off: 0, warn: 0, deny: 0, total: 0 },
})]
#[case::policy_report_owns_stdout_when_agent_context_is_also_requested(PolicyCase {
    mode: "warn",
    package: "orthohelp_fixture",
    format: Some("agent-context"),
    expected_status: EXIT_SUCCESS,
    finding: None,
    summary: SummaryCounts { off: 0, warn: 0, deny: 0, total: 0 },
})]
fn emitted_policy_report_has_stable_contract(#[case] case: PolicyCase) -> TestResult {
    let out_dir = tempfile::tempdir()?;
    let output = run_policy_check(&out_dir, case)?;

    assert_exit_status(&output, case)?;
    assert_debug_trace_is_stderr(&output)?;
    assert_one_compact_json_line(&output.stdout)?;
    let report: Value = serde_json::from_slice(&output.stdout)?;
    assert_string_field(&report, "version", EXPECTED_SCHEMA_VERSION)?;
    assert_string_field(&report, "tool", "cargo-orthohelp")?;
    assert_string_field(&report, "mode", case.mode)?;
    assert_results(&report, case.finding)?;
    assert_summary(&report, case.summary)?;
    if report != read_policy_report(&out_dir)? {
        return Err("policy-report stdout should match its generated artefact".into());
    }
    if case.format.is_some() {
        let out_path = Utf8PathBuf::from_path_buf(out_dir.path().to_path_buf())
            .map_err(|path| format!("non-UTF-8 output path: {}", path.display()))?;
        let dir = Dir::open_ambient_dir(&out_path, ambient_authority())?;
        let _agent_context = dir.read_to_string("agent-context.json")?;
    }
    Ok(())
}

fn run_policy_check(out_dir: &TempDir, case: PolicyCase) -> TestResult<Output> {
    let executable = fixtures::cargo_orthohelp_exe()?;
    let mut command = Command::new(executable.as_str());
    // Policy-only runs avoid the bridge; the combined case reuses Cargo's
    // configured target and only isolates its generated artefacts.
    command
        .current_dir(fixtures::workspace_root()?.as_std_path())
        // Debug tracing must not contaminate the machine-readable stdout.
        .env("RUST_LOG", "debug")
        .args([
            "orthohelp",
            "--check-agent-native",
            "--policy-mode",
            case.mode,
            "--package",
            case.package,
            "--out-dir",
        ])
        .arg(out_dir.path());
    if let Some(output_format) = case.format {
        command.args(["--format", output_format]);
    }
    Ok(command.output()?)
}

fn assert_exit_status(output: &Output, case: PolicyCase) -> TestResult {
    if output.status.code() != Some(case.expected_status) {
        return Err(format!(
            "expected documented process status {} for {} mode, got {:?}: {}",
            case.expected_status,
            case.mode,
            output.status,
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    if case
        .finding
        .is_some_and(|finding| finding.severity == "deny")
        && !String::from_utf8_lossy(&output.stderr).contains("PolicyViolation")
    {
        // Denial shares status 1 with every other runtime failure, so the
        // diagnostic and the report's deny count are the discriminators.
        return Err("deny finding should produce a policy validation failure".into());
    }
    Ok(())
}

fn assert_debug_trace_is_stderr(output: &Output) -> TestResult {
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("cargo-orthohelp dispatched via Cargo external-subcommand") {
        Ok(())
    } else {
        Err("RUST_LOG=debug should route tracing events to stderr".into())
    }
}

fn read_policy_report(out_dir: &TempDir) -> TestResult<Value> {
    let out_path = Utf8PathBuf::from_path_buf(out_dir.path().to_path_buf())
        .map_err(|path| format!("non-UTF-8 output path: {}", path.display()))?;
    let dir = Dir::open_ambient_dir(&out_path, ambient_authority())?;
    let serialized = dir.read_to_string("policy-report.json")?;
    Ok(serde_json::from_str(&serialized)?)
}

fn assert_one_compact_json_line(stdout: &[u8]) -> TestResult {
    if stdout
        .strip_suffix(b"\n")
        .is_some_and(|document| !document.contains(&b'\n'))
    {
        Ok(())
    } else {
        Err("stdout should contain one compact JSON document and a trailing newline".into())
    }
}

fn assert_results(report: &Value, expected: Option<Finding>) -> TestResult {
    let results = report
        .get("results")
        .and_then(Value::as_array)
        .ok_or("results should be an array")?;
    match expected {
        Some(finding) => assert_single_finding(results, &finding),
        None if results.is_empty() => Ok(()),
        None => Err(format!("results should be empty, got {results:?}").into()),
    }
}

fn assert_single_finding(results: &[Value], finding: &Finding) -> TestResult {
    let [result] = results else {
        return Err(format!("results should contain one finding, got {results:?}").into());
    };
    assert_string_field(result, "rule_id", finding.rule_id)?;
    assert_string_field(result, "code", finding.code)?;
    assert_string_field(result, "severity", finding.severity)?;
    let message = result
        .get("message")
        .and_then(Value::as_str)
        .ok_or("result message should be a string")?;
    if message.is_empty() {
        return Err("result message should not be empty".into());
    }
    if result.get("location").is_none() {
        return Err("result should contain location".into());
    }
    Ok(())
}

fn assert_summary(report: &Value, expected: SummaryCounts) -> TestResult {
    let summary = report
        .get("summary")
        .and_then(Value::as_object)
        .ok_or("summary should be an object")?;
    for (field, expected_count) in [
        ("off", expected.off),
        ("warn", expected.warn),
        ("deny", expected.deny),
        ("total", expected.total),
    ] {
        let raw_count = summary
            .get(field)
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("summary {field} should be an unsigned number"))?;
        let actual_count = usize::try_from(raw_count)?;
        if actual_count != expected_count {
            return Err(
                format!("summary {field} should be {expected_count}, got {actual_count}").into(),
            );
        }
    }
    Ok(())
}

fn assert_string_field(value: &Value, field: &str, expected: &str) -> TestResult {
    let actual = value
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{field} should be a string"))?;
    if actual == expected {
        Ok(())
    } else {
        Err(format!("{field} should be {expected:?}, got {actual:?}").into())
    }
}
