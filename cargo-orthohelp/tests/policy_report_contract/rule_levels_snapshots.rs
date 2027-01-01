//! Snapshot and adoption process contracts for per-rule severity levels.

use insta::{assert_snapshot, with_settings};
use serde_json::Value;

use super::documentation_examples::documented_example;
use super::rule_levels_support::{
    DENY_OFF_RULE, EXIT_FAILURE, EXIT_SUCCESS, EntryPresence, Expected, PolicyCase,
    REDUNDANT_OFF_RULE, TestResult, TextNeedle, WARN_FIXTURE, assert_report_matches_stdout,
    assert_status, ensure_entry, ensure_eq, ensure_stderr, json_i64, json_str, output_entry_count,
    read_output_file, run_case, run_combined_case,
};
use super::{SummaryCounts, assert_summary};
#[test]
fn combined_generation_is_blocked_by_denial_after_report_emission() -> TestResult {
    let (out_dir, output) = run_case(PolicyCase::new(
        "orthohelp_policy_deny_fixture",
        "",
        &["--format", "agent-context"],
    ))?;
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
    let (out_dir, output) = run_case(PolicyCase::new(
        "orthohelp_policy_warn_fixture",
        MIXED_RULES,
        &[],
    ))?;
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
    let (out_dir, output) = run_case(PolicyCase::new(
        "orthohelp_policy_deny_fixture",
        DENY_OFF_RULE,
        &[],
    ))?;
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
    // Normalise the temporary path before separating the placeholder from the
    // file name, so the snapshot stays stable on Windows where the report path
    // renders with a backslash.
    let stderr = String::from_utf8_lossy(&output.stderr)
        .replace(&out_dir.path().display().to_string(), "<OUT>")
        .replace('\\', "/");
    with_settings!({snapshot_path => "snapshots", prepend_module_to_snapshot => false}, {
        assert_snapshot!("policy_rule_levels__filtered_stderr.txt", stderr);
    });
    Ok(())
}

#[test]
fn adoption_fixture_runs_without_root_type_or_bridge() -> TestResult {
    let extra = "[package.metadata.ortho_config.policy]\nmode = \"warn\"\n\n[package.metadata.ortho_config.policy.rules]\n\"agent-native.config.redundant-exception\" = \"off\"\n";
    let (out_dir, output) = run_case(PolicyCase::new(
        "orthohelp_policy_adoption_fixture",
        extra,
        &[],
    ))?;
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
    let args = ["--format", "agent-context", "--policy-mode", "deny"];
    let (base_dir, base_output) = run_combined_case(PolicyCase::new(WARN_FIXTURE, "", &args))?;
    assert_combined_report(
        &base_dir,
        &base_output,
        "combined baseline run",
        SummaryCounts {
            off: 0,
            warn: 1,
            deny: 0,
            total: 1,
        },
    )?;
    let (configured_dir, configured_output) =
        run_combined_case(PolicyCase::new(WARN_FIXTURE, REDUNDANT_OFF_RULE, &args))?;
    assert_combined_report(
        &configured_dir,
        &configured_output,
        "combined configured-level run",
        SummaryCounts {
            off: 0,
            warn: 0,
            deny: 0,
            total: 0,
        },
    )?;
    let base_context = read_output_file(&base_dir, "agent-context.json")?;
    let configured_context = read_output_file(&configured_dir, "agent-context.json")?;
    ensure_eq(
        Expected {
            actual: &configured_context,
            expectation: "configured levels must not reach agent context",
        },
        &base_context,
    )?;
    let context: Value = serde_json::from_str(&configured_context)?;
    ensure_eq(
        Expected {
            actual: &json_str(&context, &["policy", "agent_native"])?,
            expectation: "advertised mode stays configured warn",
        },
        &"warn",
    )?;
    for leaked in [
        "config.redundant-exception",
        "redundant-exception",
        "\"off\"",
    ] {
        if configured_context.contains(leaked) {
            return Err(
                format!("agent context must not leak configured level text {leaked:?}").into(),
            );
        }
    }
    Ok(())
}

/// Asserts one combined-generation run wrote a report with the expected counts.
fn assert_combined_report(
    out_dir: &tempfile::TempDir,
    output: &std::process::Output,
    context: &str,
    expected: SummaryCounts,
) -> TestResult {
    assert_status(output, EXIT_SUCCESS, context)?;
    let report = assert_report_matches_stdout(out_dir, output)?;
    ensure_eq(
        Expected {
            actual: &json_str(&report, &["mode"])?,
            expectation: "override applies only to the report mode",
        },
        &"deny",
    )?;
    assert_summary(&report, expected)?;
    ensure_entry(out_dir, "agent-context.json", EntryPresence::Present)
}

/// Runs the exact `guide-policy-rules` table through a real package manifest.
///
/// The documentation-example contract parses the published table statically;
/// this case proves the same literal text is valid Cargo metadata and changes
/// the executed report and exit status as the guide promises. The companion
/// `guide-policy-config` example supplies the documented exceptions, so the
/// rules have findings to affect without copying either table.
#[test]
fn documented_rule_levels_table_runs_through_a_real_manifest() -> TestResult {
    let example = documented_example("guide-policy-rules")?;
    if example.language != "toml" {
        return Err(format!(
            "guide-policy-rules should be TOML, got {}",
            example.language
        )
        .into());
    }
    let config_example = documented_example("guide-policy-config")?;
    let exceptions = config_example
        .body
        .split_once("[[package.metadata.ortho_config.policy.exceptions]]")
        .map(|(_, rest)| format!("[[package.metadata.ortho_config.policy.exceptions]]{rest}"))
        .ok_or("guide-policy-config should declare exceptions")?;
    let policy_table = format!("{}\n{exceptions}", example.body);
    let (out_dir, output) = run_case(PolicyCase::new(
        "orthohelp_policy_adoption_fixture",
        &policy_table,
        &[],
    ))?;
    assert_status(&output, EXIT_FAILURE, "guide rules table denial")?;
    let report = assert_report_matches_stdout(&out_dir, &output)?;
    ensure_eq(
        Expected {
            actual: &json_str(&report, &["mode"])?,
            expectation: "guide table sets deny mode",
        },
        &"deny",
    )?;
    ensure_eq(
        Expected {
            actual: &json_i64(&report, &["summary", "deny"])?,
            expectation: "promoted redundant exception is a denial",
        },
        &1,
    )?;
    ensure_eq(
        Expected {
            actual: &json_i64(&report, &["summary", "total"])?,
            expectation: "guide table leaves one finding",
        },
        &1,
    )?;
    ensure_stderr(
        &output,
        &[TextNeedle {
            text: "PolicyViolation",
            expectation: "guide table denial reports a policy violation",
        }],
        &[],
    )
}
