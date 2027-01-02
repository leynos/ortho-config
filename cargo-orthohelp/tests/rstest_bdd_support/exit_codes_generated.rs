//! Steps for the generated-context exit-code coverage scenarios.
//!
//! The scenarios run the shipped `cargo-orthohelp` binary through the shared
//! harness, parse its agent-context stdout into the public `AgentContext`, and
//! call the public `check_exit_codes` rule. They therefore prove the generated
//! fixture declarations reach the rule a consumer calls, rather than only
//! hand-built contexts. The context is parsed once per scenario and cached so
//! a scenario checking several modes does not re-parse the document.

use cargo_orthohelp::policy::rules::exit_codes::check_exit_codes;
use cargo_orthohelp::policy::{PolicyMode, PolicyReport, PolicyResult, PolicySeverity};
use ortho_config::AgentContext;
use rstest_bdd_macros::{then, when};

use crate::rstest_bdd_support::behaviour::steps::{OrthoHelpContext, StepResult};
use crate::rstest_bdd_support::step_assertions::require;

/// Scenario-local cache of the parsed generated context.
///
/// The shared harness records the binary's stdout in `last_output`; parsing it
/// once keeps each mode-checking step independent of the previous step's
/// borrow of the scenario state.
fn generated_report(
    orthohelp_context: &OrthoHelpContext,
    mode: PolicyMode,
) -> StepResult<PolicyReport> {
    let stdout = orthohelp_context
        .last_output
        .with_ref(|output| output.stdout.clone())
        .ok_or("the generated agent context should be recorded first")?;
    let context: AgentContext = serde_json::from_slice(&stdout)?;
    Ok(check_exit_codes(&context, mode))
}

/// Clones the report the scenario stored after checking the context.
fn stored_report(orthohelp_context: &OrthoHelpContext) -> StepResult<PolicyReport> {
    orthohelp_context
        .exit_code_report
        .with_ref(Clone::clone)
        .ok_or_else(|| "the generated context should have been checked first".into())
}

/// Requires one finding to carry the stable missing-code shape.
fn require_missing_finding_shape(finding: &PolicyResult) -> StepResult<()> {
    require(
        finding.code == "exit_code_missing",
        format!(
            "the generated fixture should only have missing-code findings, got {:?}",
            finding.code
        ),
    )?;
    require(
        finding.rule_id == "agent-native.output.exit-codes",
        format!("unexpected rule identifier {:?}", finding.rule_id),
    )?;
    require(
        finding.severity == PolicySeverity::Deny,
        format!(
            "deny mode should label findings as hard failures, got {:?}",
            finding.severity
        ),
    )
}

/// Parses a comma-separated expected class list.
fn expected_classes(spec: &str) -> Vec<&str> {
    spec.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect()
}

/// Parses a scenario mode name into its policy mode.
fn parse_mode(mode: &str) -> StepResult<PolicyMode> {
    match mode {
        "off" => Ok(PolicyMode::Off),
        "warn" => Ok(PolicyMode::Warn),
        "deny" => Ok(PolicyMode::Deny),
        other => Err(format!("unknown policy mode {other}").into()),
    }
}

#[when("the generated context is checked by the exit-code coverage rule in \"{mode}\" mode")]
fn check_generated_in_mode(
    orthohelp_context: &mut OrthoHelpContext,
    mode: String,
) -> StepResult<()> {
    let policy_mode = parse_mode(&mode)?;
    let report = generated_report(orthohelp_context, policy_mode)?;
    orthohelp_context.exit_code_report.set(report);
    Ok(())
}

#[then("the generated exit-code report reports exactly the missing classes \"{classes}\"")]
fn generated_missing_classes(
    orthohelp_context: &mut OrthoHelpContext,
    classes: String,
) -> StepResult<()> {
    let report = stored_report(orthohelp_context)?;
    let expected = expected_classes(&classes);
    require(
        report.results.len() == expected.len(),
        format!(
            "expected exactly the missing classes {expected:?}, got {:#?}",
            report.results
        ),
    )?;
    for finding in &report.results {
        require_missing_finding_shape(finding)?;
    }
    for name in &expected {
        let needle = format!("`{name}`");
        require(
            report
                .results
                .iter()
                .any(|finding| finding.message.contains(&needle)),
            format!(
                "no finding names uncovered class {needle}: {:#?}",
                report.results
            ),
        )?;
    }
    require(
        report.results.iter().all(|finding| {
            finding
                .message
                .starts_with("the command at position 4 in command-path order")
                && !finding.message.contains("nested_fixture")
        }),
        format!(
            "the only uncovered class belongs to the fourth command (grant-access), and no command path is echoed: {:#?}",
            report.results
        ),
    )?;
    require(
        report.summary.deny == expected.len(),
        format!(
            "the deny count should match the number of uncovered classes: expected {}, got {}",
            expected.len(),
            report.summary.deny
        ),
    )
}

#[then("the generated exit-code report has no findings")]
fn generated_no_findings(orthohelp_context: &mut OrthoHelpContext) -> StepResult<()> {
    let report = stored_report(orthohelp_context)?;
    require(
        report.results.is_empty(),
        format!("expected no findings, got {:#?}", report.results),
    )?;
    require(
        report.summary.total == 0,
        format!(
            "the summary total should be zero, got {}",
            report.summary.total
        ),
    )
}

#[then("every generated exit-code finding has severity \"{severity}\"")]
fn generated_finding_severity(
    orthohelp_context: &mut OrthoHelpContext,
    severity: String,
) -> StepResult<()> {
    let report = stored_report(orthohelp_context)?;
    let expected = match severity.as_str() {
        "warn" => PolicySeverity::Warn,
        "deny" => PolicySeverity::Deny,
        other => return Err(format!("unknown policy severity {other}").into()),
    };
    require(
        !report.results.is_empty(),
        "the severity check needs at least one finding",
    )?;
    for finding in &report.results {
        require(
            finding.severity == expected,
            format!(
                "every finding should carry {expected:?}, got {:?}",
                finding.severity
            ),
        )?;
    }
    let expected_count = report.results.len();
    match expected {
        PolicySeverity::Warn => require(
            report.summary.warn == expected_count,
            format!(
                "warn count should be {expected_count}, got {}",
                report.summary.warn
            ),
        ),
        _ => require(
            report.summary.deny == expected_count,
            format!(
                "deny count should be {expected_count}, got {}",
                report.summary.deny
            ),
        ),
    }
}
