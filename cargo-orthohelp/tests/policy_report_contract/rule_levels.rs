//! Process contracts for per-rule severity levels.

use std::process::Command;

use insta::{assert_snapshot, with_settings};
use serde_json::Value;

use super::policy_levels::isolated_policy_package;
use super::rule_levels_support::{
    DENY_OFF_RULE, DENY_WARN_RULE, EXIT_FAILURE, EXIT_SUCCESS, EXIT_USAGE, SECRET, TestResult,
    WARN_RULES, assert_report_matches_stdout, assert_status, ensure_absent, ensure_contains,
    ensure_eq, ensure_excludes, ensure_present, json_i64, json_str, output_entry_count,
    read_output_file, run, write_output_file,
};
use super::{SummaryCounts, assert_summary};

#[test]
fn warn_promotion_is_repeatable_and_matches_report_json() -> TestResult {
    for run_index in 0..2 {
        let (out_dir, output) = run("orthohelp_policy_warn_fixture", WARN_RULES, &[])?;
        assert_status(&output, EXIT_SUCCESS, "warn promotion")?;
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
        ensure_contains(
            &String::from_utf8_lossy(&output.stderr),
            "findings: 0 warn, 1 deny",
            &format!("stderr on run {run_index} should report the promoted counts"),
        )?;
    }
    Ok(())
}

#[test]
fn deny_mode_enforces_a_promoted_warning_and_writes_report_first() -> TestResult {
    let (out_dir, output) = run(
        "orthohelp_policy_warn_fixture",
        WARN_RULES,
        &["--policy-mode", "deny"],
    )?;
    assert_status(&output, EXIT_FAILURE, "deny override with promoted rule")?;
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
    ensure_contains(
        &String::from_utf8_lossy(&output.stderr),
        "PolicyViolation",
        "deny override should report a policy violation",
    )
}

#[test]
fn deny_downgrade_suppression_and_override_semantics() -> TestResult {
    verify_deny_downgrade()?;
    verify_deny_suppression()?;
    verify_override_to_off()
}

fn verify_deny_downgrade() -> TestResult {
    let (out_dir, output) = run("orthohelp_policy_deny_fixture", DENY_WARN_RULE, &[])?;
    assert_status(&output, EXIT_SUCCESS, "sole denial downgraded to warn")?;
    let report = assert_report_matches_stdout(&out_dir, &output)?;
    assert_summary(
        &report,
        SummaryCounts {
            off: 0,
            warn: 1,
            deny: 0,
            total: 1,
        },
    )
}

fn verify_deny_suppression() -> TestResult {
    let (out_dir, output) = run("orthohelp_policy_deny_fixture", DENY_OFF_RULE, &[])?;
    assert_status(&output, EXIT_SUCCESS, "sole denial suppressed")?;
    let report = assert_report_matches_stdout(&out_dir, &output)?;
    assert_summary(
        &report,
        SummaryCounts {
            off: 0,
            warn: 0,
            deny: 0,
            total: 0,
        },
    )
}

fn verify_override_to_off() -> TestResult {
    let (out_dir, output) = run(
        "orthohelp_policy_deny_fixture",
        DENY_OFF_RULE,
        &["--policy-mode", "off"],
    )?;
    assert_status(&output, EXIT_SUCCESS, "override to off")?;
    let report = assert_report_matches_stdout(&out_dir, &output)?;
    assert_summary(
        &report,
        SummaryCounts {
            off: 0,
            warn: 0,
            deny: 0,
            total: 0,
        },
    )?;
    ensure_eq(
        &json_str(&report, &["mode"])?,
        &"off",
        "override should report off mode",
    )?;
    ensure_contains(
        &String::from_utf8_lossy(&output.stderr),
        "nothing was checked",
        "override to off should emit the existing non-evaluation message",
    )
}

#[test]
fn invalid_levels_fail_without_report_or_generation() -> TestResult {
    let bad = format!(
        "[package.metadata.ortho_config.policy.rules]\n\"agent-native.config.typo\" = \"{SECRET}\"\n"
    );
    let (out_dir, output) = run(
        "orthohelp_policy_warn_fixture",
        &bad,
        &["--format", "agent-context"],
    )?;
    assert_status(&output, EXIT_FAILURE, "invalid rules")?;
    ensure_absent(&out_dir, "policy-report.json", "no report on invalid rules")?;
    ensure_absent(
        &out_dir,
        "agent-context.json",
        "no generation on invalid rules",
    )?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    ensure_contains(&stderr, "MetadataJson", "invalid rules error category")?;
    ensure_excludes(&stderr, SECRET, "metadata error must not echo raw value")
}

#[test]
fn bad_cli_mode_is_a_usage_error_without_report() -> TestResult {
    let (out_dir, output) = run(
        "orthohelp_policy_warn_fixture",
        "",
        &["--policy-mode", "strict"],
    )?;
    assert_status(&output, EXIT_USAGE, "invalid CLI mode")?;
    ensure_absent(&out_dir, "policy-report.json", "no report on usage error")
}

#[test]
fn report_write_failure_is_an_operational_failure() -> TestResult {
    let isolated = isolated_policy_package("orthohelp_policy_warn_fixture", WARN_RULES)?;
    let parent = tempfile::tempdir()?;
    write_output_file(&parent, "not-a-directory", "occupied")?;
    let out_file = parent.path().join("not-a-directory");
    let exe = super::fixtures::cargo_orthohelp_exe()?;
    let mut command = Command::new(exe.as_str());
    command
        .current_dir(isolated.root.as_std_path())
        .env("CARGO_NET_OFFLINE", "true")
        .arg("orthohelp")
        .arg("--check-agent-native")
        .arg("--out-dir")
        .arg(&out_file);
    let output = command.output()?;
    assert_status(&output, EXIT_FAILURE, "report write failure")?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    ensure_contains(&stderr, "Io", "write failure should surface an I/O error")?;
    ensure_excludes(
        &stderr,
        "PolicyViolation",
        "operational failure is not a policy denial",
    )
}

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
    ensure_absent(
        &out_dir,
        "agent-context.json",
        "generation must be skipped after denial",
    )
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
        &json_i64(&mixed, &["summary", "warn"])?,
        &2,
        "mixed report has two warnings",
    )?;
    ensure_eq(
        &json_i64(&mixed, &["summary", "deny"])?,
        &2,
        "mixed report has two denials",
    )?;
    ensure_eq(
        &json_i64(&mixed, &["summary", "total"])?,
        &4,
        "mixed report has four rows",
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
        &json_i64(&filtered, &["summary", "total"])?,
        &0,
        "filtered report has no rows",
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
        &json_str(&report, &["mode"])?,
        &"warn",
        "adoption report uses configured mode",
    )?;
    ensure_eq(
        &json_i64(&report, &["summary", "total"])?,
        &0,
        "adoption report has no findings",
    )?;
    let entries = output_entry_count(&out_dir)?;
    ensure_eq(&entries, &1, "only the policy report is written")?;
    ensure_present(&out_dir, "policy-report.json", "report exists")?;
    ensure_absent(&out_dir, "agent-context.json", "no generation artefact")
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
        &json_str(&report, &["mode"])?,
        &"deny",
        "report mode is overridden",
    )?;
    ensure_eq(
        &json_i64(&report, &["summary", "warn"])?,
        &1,
        "warning remains a warning under deny",
    )?;
    ensure_eq(
        &json_i64(&report, &["summary", "deny"])?,
        &0,
        "no deny row is produced",
    )?;
    ensure_present(
        &out_dir,
        "agent-context.json",
        "agent context is generated after a warn-only report",
    )?;
    let context: Value = serde_json::from_str(&read_output_file(&out_dir, "agent-context.json")?)?;
    ensure_eq(
        &json_str(&context, &["policy", "agent_native"])?,
        &"warn",
        "advertised mode stays configured warn",
    )
}
