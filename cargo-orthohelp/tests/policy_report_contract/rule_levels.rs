//! Process contracts for per-rule severity levels.

use std::process::Command;

use super::policy_levels::isolated_policy_package;
use super::rule_levels_support::{
    DENY_OFF_RULE, DENY_WARN_RULE, EXIT_FAILURE, EXIT_SUCCESS, EXIT_USAGE, EntryPresence, Expected,
    PolicyCase, SECRET, TestResult, TextForbidden, TextNeedle, WARN_RULES,
    assert_report_matches_stdout, assert_status, ensure_entry, ensure_eq, ensure_stderr, json_str,
    run_case, write_output_file,
};
use super::{SummaryCounts, assert_summary};

#[test]
fn warn_promotion_is_repeatable_and_matches_report_json() -> TestResult {
    for run_index in 0..2 {
        let (out_dir, output) = run_case(PolicyCase::new(
            "orthohelp_policy_warn_fixture",
            WARN_RULES,
            &[],
        ))?;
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
        ensure_stderr(
            &output,
            &[TextNeedle {
                text: "findings: 0 warn, 1 deny",
                expectation: &format!(
                    "stderr on run {run_index} should report the promoted counts"
                ),
            }],
            &[],
        )?;
    }
    Ok(())
}

#[test]
fn deny_mode_enforces_a_promoted_warning_and_writes_report_first() -> TestResult {
    let (out_dir, output) = run_case(PolicyCase::new(
        "orthohelp_policy_warn_fixture",
        WARN_RULES,
        &["--policy-mode", "deny"],
    ))?;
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
    ensure_stderr(
        &output,
        &[TextNeedle {
            text: "PolicyViolation",
            expectation: "deny override should report a policy violation",
        }],
        &[],
    )
}

#[test]
fn deny_downgrade_suppression_and_override_semantics() -> TestResult {
    for (rules, context, expected) in [
        (
            DENY_WARN_RULE,
            "sole denial downgraded to warn",
            SummaryCounts {
                off: 0,
                warn: 1,
                deny: 0,
                total: 1,
            },
        ),
        (
            DENY_OFF_RULE,
            "sole denial suppressed",
            SummaryCounts {
                off: 0,
                warn: 0,
                deny: 0,
                total: 0,
            },
        ),
    ] {
        let (out_dir, output) =
            run_case(PolicyCase::new("orthohelp_policy_deny_fixture", rules, &[]))?;
        assert_status(&output, EXIT_SUCCESS, context)?;
        let report = assert_report_matches_stdout(&out_dir, &output)?;
        assert_summary(&report, expected)?;
    }
    verify_override_to_off()
}

fn verify_override_to_off() -> TestResult {
    let (out_dir, output) = run_case(PolicyCase::new(
        "orthohelp_policy_deny_fixture",
        DENY_OFF_RULE,
        &["--policy-mode", "off"],
    ))?;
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
        Expected {
            actual: &json_str(&report, &["mode"])?,
            expectation: "override should report off mode",
        },
        &"off",
    )?;
    ensure_stderr(
        &output,
        &[TextNeedle {
            text: "nothing was checked",
            expectation: "override to off should emit the existing non-evaluation message",
        }],
        &[],
    )
}

#[test]
fn invalid_levels_fail_without_report_or_generation() -> TestResult {
    let bad = format!(
        "[package.metadata.ortho_config.policy.rules]\n\"agent-native.config.typo\" = \"{SECRET}\"\n"
    );
    let (out_dir, output) = run_case(PolicyCase::new(
        "orthohelp_policy_warn_fixture",
        &bad,
        &["--format", "agent-context"],
    ))?;
    assert_status(&output, EXIT_FAILURE, "invalid rules")?;
    ensure_entry(&out_dir, "policy-report.json", EntryPresence::Absent)?;
    ensure_entry(&out_dir, "agent-context.json", EntryPresence::Absent)?;
    ensure_stderr(
        &output,
        &[TextNeedle {
            text: "MetadataJson",
            expectation: "invalid rules error category",
        }],
        &[TextForbidden {
            text: SECRET,
            expectation: "metadata error must not echo raw value",
        }],
    )
}

#[test]
fn bad_cli_mode_is_a_usage_error_without_report() -> TestResult {
    let (out_dir, output) = run_case(PolicyCase::new(
        "orthohelp_policy_warn_fixture",
        "",
        &["--policy-mode", "strict"],
    ))?;
    assert_status(&output, EXIT_USAGE, "invalid CLI mode")?;
    ensure_entry(&out_dir, "policy-report.json", EntryPresence::Absent)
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
    ensure_stderr(
        &output,
        &[TextNeedle {
            text: "Io",
            expectation: "write failure should surface an I/O error",
        }],
        &[TextForbidden {
            text: "PolicyViolation",
            expectation: "operational failure is not a policy denial",
        }],
    )
}
