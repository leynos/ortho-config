//! Snapshot and adoption process contracts for per-rule severity levels.

use std::process::Command;

use insta::{assert_snapshot, with_settings};
use serde_json::Value;

use super::rule_levels_support::{
    DENY_OFF_RULE, EXIT_FAILURE, EXIT_SUCCESS, EntryPresence, Expected, TestResult,
    assert_report_matches_stdout, assert_status, ensure_entry, ensure_eq, json_i64, json_str,
    output_entry_count, read_output_file, run,
};
use super::{SummaryCounts, assert_summary};
#[test]
fn combined_generation_is_blocked_by_denial_after_report_emission() -> TestResult {
    let (out_dir, output) = run(
        "orthohelp_policy_deny_fixture",
        "",
        &["--format", "agent-context"],
    )?;
    assert_status(&output, EXIT_FAILURE, "denial blocks generation")?;
    let report = assert_report_matches_stdout(&out_dir, &output)?;
    assert_summary(
        &report,
        SummaryCounts {
            off: 0,
            warn: 0,
            deny: 1,
            total: 1,
        },
    )?;
    ensure_entry(&out_dir, "agent-context.json", EntryPresence::Absent)
}

const MIXED_RULES: &str = r#"
[[package.metadata.ortho_config.policy.exceptions]]
kind = "flag"
name = "bad flag"
reason = "malformed on purpose"

[[package.metadata.ortho_config.policy.exceptions]]
kind = "verb"
name = "get"
reason = "duplicate verb"

[package.metadata.ortho_config.policy.rules]
"agent-native.config.redundant-exception" = "deny"
"agent-native.config.malformed-exception" = "warn"
"#;

#[test]
fn mixed_report_matches_snapshot() -> TestResult {
    let (out_dir, output) = run("orthohelp_policy_warn_fixture", MIXED_RULES, &[])?;
    assert_status(&output, EXIT_SUCCESS, "mixed report run")?;
    let mixed = assert_report_matches_stdout(&out_dir, &output)?;
    ensure_eq(
        Expected {
            actual: &json_i64(&mixed, &["summary", "warn"])?,
            expectation: "mixed report has two warnings",
        },
        &2,
    )?;
    ensure_eq(
        Expected {
            actual: &json_i64(&mixed, &["summary", "deny"])?,
            expectation: "mixed report has two denials",
        },
        &2,
    )?;
    ensure_eq(
        Expected {
            actual: &json_i64(&mixed, &["summary", "total"])?,
            expectation: "mixed report has four rows",
        },
        &4,
    )?;
    let mixed_json = serde_json::to_string_pretty(&mixed)?;
    with_settings!({snapshot_path => "snapshots", prepend_module_to_snapshot => false}, {
        assert_snapshot!("policy_rule_levels__mixed_report.json", mixed_json);
    });
    Ok(())
}

#[test]
fn filtered_report_and_stderr_match_snapshots() -> TestResult {
    let (out_dir, output) = run("orthohelp_policy_deny_fixture", DENY_OFF_RULE, &[])?;
    assert_status(&output, EXIT_SUCCESS, "filtered report run")?;
    let filtered = assert_report_matches_stdout(&out_dir, &output)?;
    if !filtered
        .get("results")
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty)
    {
        return Err("filtered results should be empty".into());
    }
    ensure_eq(
        Expected {
            actual: &json_i64(&filtered, &["summary", "total"])?,
            expectation: "filtered report has no rows",
        },
        &0,
    )?;
    let filtered_json = serde_json::to_string_pretty(&filtered)?;
    with_settings!({snapshot_path => "snapshots", prepend_module_to_snapshot => false}, {
        assert_snapshot!("policy_rule_levels__filtered_report.json", filtered_json);
    });
    let stderr = String::from_utf8_lossy(&output.stderr)
        .replace(&out_dir.path().display().to_string(), "<OUT>");
    with_settings!({snapshot_path => "snapshots", prepend_module_to_snapshot => false}, {
        assert_snapshot!("policy_rule_levels__filtered_stderr.txt", stderr);
    });
    Ok(())
}

#[test]
fn adoption_fixture_runs_without_root_type_or_bridge() -> TestResult {
    let extra = "[package.metadata.ortho_config.policy]\nmode = \"warn\"\n\n[package.metadata.ortho_config.policy.rules]\n\"agent-native.config.redundant-exception\" = \"off\"\n";
    let (out_dir, output) = run("orthohelp_policy_adoption_fixture", extra, &[])?;
    assert_status(&output, EXIT_SUCCESS, "adoption policy check")?;
    let report = assert_report_matches_stdout(&out_dir, &output)?;
    ensure_eq(
        Expected {
            actual: &json_str(&report, &["mode"])?,
            expectation: "adoption report uses configured mode",
        },
        &"warn",
    )?;
    ensure_eq(
        Expected {
            actual: &json_i64(&report, &["summary", "total"])?,
            expectation: "adoption report has no findings",
        },
        &0,
    )?;
    let entries = output_entry_count(&out_dir)?;
    ensure_eq(
        Expected {
            actual: &entries,
            expectation: "only the policy report is written",
        },
        &1,
    )?;
    ensure_entry(&out_dir, "policy-report.json", EntryPresence::Present)?;
    ensure_entry(&out_dir, "agent-context.json", EntryPresence::Absent)
}

#[test]
fn combined_generation_ignores_report_mode_override() -> TestResult {
    let out_dir = tempfile::tempdir()?;
    let exe = super::fixtures::cargo_orthohelp_exe()?;
    let mut command = Command::new(exe.as_str());
    command
        .current_dir(super::fixtures::workspace_root()?.as_std_path())
        .env("CARGO_NET_OFFLINE", "true")
        .arg("orthohelp")
        .arg("--check-agent-native")
        .arg("--format")
        .arg("agent-context")
        .arg("--policy-mode")
        .arg("deny")
        .arg("--package")
        .arg("orthohelp_policy_warn_fixture")
        .arg("--out-dir")
        .arg(out_dir.path());
    let output = command.output()?;
    assert_status(
        &output,
        EXIT_SUCCESS,
        "combined generation with report override",
    )?;
    let report = assert_report_matches_stdout(&out_dir, &output)?;
    ensure_eq(
        Expected {
            actual: &json_str(&report, &["mode"])?,
            expectation: "report mode is overridden",
        },
        &"deny",
    )?;
    ensure_eq(
        Expected {
            actual: &json_i64(&report, &["summary", "warn"])?,
            expectation: "warning remains a warning under deny",
        },
        &1,
    )?;
    ensure_eq(
        Expected {
            actual: &json_i64(&report, &["summary", "deny"])?,
            expectation: "no deny row is produced",
        },
        &0,
    )?;
    ensure_entry(&out_dir, "agent-context.json", EntryPresence::Present)?;
    let context: Value = serde_json::from_str(&read_output_file(&out_dir, "agent-context.json")?)?;
    ensure_eq(
        Expected {
            actual: &json_str(&context, &["policy", "agent_native"])?,
            expectation: "advertised mode stays configured warn",
        },
        &"warn",
    )
}
