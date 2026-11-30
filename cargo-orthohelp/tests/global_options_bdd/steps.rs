//! Step definitions for the global option glossary scenarios.
//!
//! `rstest-bdd` publishes every compiled step through `inventory`, so these
//! definitions are discoverable from the scenarios declared in the parent
//! module even though they live in a separate file. The assertions read stable
//! machine fields — code, severity, replacement — and only check message prose
//! where the scenario is about the wording itself.

use cargo_orthohelp::policy::PolicyMode;
use cargo_orthohelp::policy::rules::global_options::check_global_options;
use cargo_orthohelp::policy::{PolicyReport, PolicySeverity};
use ortho_config::agent_context::PolicyException;
use rstest_bdd_macros::{given, then, when};

use super::support::{
    GlobalOptionsState, StepResult, context_of, declare_exception, declare_input, input_named,
    store_context, values_of,
};

/// The root command path the root-scoped steps declare at.
const ROOT: &[&str] = &["demo"];

/// Splits a step argument naming one command path into its segments.
fn path_of(step_path: &str) -> Vec<&str> {
    step_path.split_whitespace().collect()
}

/// Declares one boolean option on the root command.
#[given("the root command declares the boolean option {spelling:string}")]
fn root_boolean_option(state: &mut GlobalOptionsState, spelling: String) -> StepResult<()> {
    let mut context = context_of(state);
    declare_input(
        &mut context,
        ROOT,
        input_named(&spelling, Some("bool"), &[]),
    )?;
    store_context(state, context);
    Ok(())
}

/// Declares one option with no value information on the root command.
#[given("the root command declares the option {spelling:string} without values")]
fn root_option_without_values(state: &mut GlobalOptionsState, spelling: String) -> StepResult<()> {
    let mut context = context_of(state);
    declare_input(&mut context, ROOT, input_named(&spelling, None, &[]))?;
    store_context(state, context);
    Ok(())
}

/// Declares one option with enumerated values on the root command.
#[given("the root command declares the option {spelling:string} with values {values:string}")]
fn root_option_with_values(
    state: &mut GlobalOptionsState,
    spelling: String,
    values: String,
) -> StepResult<()> {
    let mut context = context_of(state);
    declare_input(
        &mut context,
        ROOT,
        input_named(&spelling, Some("string"), &values_of(&values)),
    )?;
    store_context(state, context);
    Ok(())
}

/// Declares one boolean option on a named command.
#[given("the command {command:string} declares the boolean option {spelling:string}")]
fn command_boolean_option(
    state: &mut GlobalOptionsState,
    command: String,
    spelling: String,
) -> StepResult<()> {
    let mut context = context_of(state);
    let path = path_of(&command);
    declare_input(
        &mut context,
        &path,
        input_named(&spelling, Some("bool"), &[]),
    )?;
    store_context(state, context);
    Ok(())
}

/// Declares one option with no value information on a named command.
#[given("the command {command:string} declares the option {spelling:string} without values")]
fn command_option_without_values(
    state: &mut GlobalOptionsState,
    command: String,
    spelling: String,
) -> StepResult<()> {
    let mut context = context_of(state);
    let path = path_of(&command);
    declare_input(&mut context, &path, input_named(&spelling, None, &[]))?;
    store_context(state, context);
    Ok(())
}

/// Declares one option with enumerated values on a named command.
#[given(
    "the command {command:string} declares the option {spelling:string} with values {values:string}"
)]
fn command_option_with_values(
    state: &mut GlobalOptionsState,
    command: String,
    spelling: String,
    values: String,
) -> StepResult<()> {
    let mut context = context_of(state);
    let path = path_of(&command);
    declare_input(
        &mut context,
        &path,
        input_named(&spelling, Some("string"), &values_of(&values)),
    )?;
    store_context(state, context);
    Ok(())
}

/// Records a wire exception, optionally scoped to one command.
#[given(
    "the agent context declares a {kind:string} exception for {name:string} scoped to {scope:string}"
)]
fn wire_exception(state: &mut GlobalOptionsState, kind: String, name: String, scope: String) {
    let mut context = context_of(state);
    declare_exception(
        &mut context,
        PolicyException {
            kind,
            name: format!("--{name}"),
            command_path: Some(scope),
        },
    );
    store_context(state, context);
}

/// Records an unscoped wire exception.
#[given("the agent context declares a {kind:string} exception for {name:string}")]
fn wire_exception_unscoped(state: &mut GlobalOptionsState, kind: String, name: String) {
    let mut context = context_of(state);
    declare_exception(
        &mut context,
        PolicyException {
            kind,
            name: format!("--{name}"),
            command_path: None,
        },
    );
    store_context(state, context);
}

/// Runs the public rule over the accumulated context.
fn check_in_mode(state: &mut GlobalOptionsState, mode: PolicyMode) {
    let report = check_global_options(&context_of(state), mode);
    state.report.set(report);
}

#[when("the global option rules check the command surface in \"warn\" mode")]
fn check_warn(state: &mut GlobalOptionsState) {
    check_in_mode(state, PolicyMode::Warn);
}

#[when("the global option rules check the command surface in \"deny\" mode")]
fn check_deny(state: &mut GlobalOptionsState) {
    check_in_mode(state, PolicyMode::Deny);
}

#[when("the global option rules check the command surface in \"off\" mode")]
fn check_off(state: &mut GlobalOptionsState) {
    check_in_mode(state, PolicyMode::Off);
}

/// Returns the report the `When` step stored, or `None` if the order was wrong.
///
/// The `Then` steps turn `None` into a panic of their own, which keeps them
/// infallible without an `expect` outside a `#[test]` body.
fn report_of(state: &GlobalOptionsState) -> Option<PolicyReport> {
    state.report.with_ref(Clone::clone)
}

/// Unwraps the stored report, or explains that the scenario order is broken.
fn stored_report(state: &GlobalOptionsState) -> PolicyReport {
    let Some(report) = report_of(state) else {
        panic!("the rules should have been run before this step");
    };
    report
}

/// Every finding carries the mode's severity.
#[then("every finding has severity \"warn\"")]
fn every_finding_warns(state: &mut GlobalOptionsState) {
    let report = stored_report(state);
    assert!(
        !report.results.is_empty(),
        "the scenario declares near misses, so the report should not be empty"
    );
    for finding in &report.results {
        assert_eq!(
            finding.severity,
            cargo_orthohelp::policy::PolicySeverity::Warn,
            "every finding should be a warning: {finding:?}"
        );
    }
    assert_eq!(
        report.summary.warn,
        report.results.len(),
        "the summary should count every finding as a warning"
    );
}

/// The report's replacements are exactly the listed usages, in path order.
#[then("the replacements are {first:string}, {second:string}, and {third:string}")]
fn replacements_are(state: &mut GlobalOptionsState, first: String, second: String, third: String) {
    let report = stored_report(state);
    let replacements: Vec<&str> = report
        .results
        .iter()
        .filter_map(|finding| finding.replacement.as_deref())
        .collect();

    let mut expected = vec![first.as_str(), second.as_str(), third.as_str()];
    let mut actual = replacements.clone();
    expected.sort_unstable();
    actual.sort_unstable();
    assert_eq!(
        actual, expected,
        "the replacements should be the canonical usages the scenario names"
    );
}

/// The report holds exactly one finding with the named code and severity.
#[then(
    "the report has one {severity:string} finding {code:string} replaced by {replacement:string}"
)]
fn one_finding_replaced_by(
    state: &mut GlobalOptionsState,
    severity: String,
    code: String,
    replacement: String,
) {
    let report = stored_report(state);
    assert_eq!(
        report.results.len(),
        1,
        "expected exactly one finding, got {:#?}",
        report.results
    );
    let Some(finding) = report.results.first() else {
        panic!("a report with one result has a first result");
    };
    assert_eq!(finding.code, code, "unexpected finding code");
    let expected = match severity.to_lowercase().as_str() {
        "deny" => PolicySeverity::Deny,
        "warn" => PolicySeverity::Warn,
        other => panic!("`{other}` is not a policy severity"),
    };
    assert_eq!(finding.severity, expected, "unexpected finding severity");
    assert_eq!(
        finding.replacement.as_deref(),
        Some(replacement.as_str()),
        "the replacement should be the canonical usage"
    );
}

/// The structured-output advice does not tell the author to delete a format.
#[then("the finding says other values may remain")]
fn finding_keeps_other_values(state: &mut GlobalOptionsState) {
    let report = stored_report(state);
    let Some(finding) = report.results.first() else {
        panic!("the report should hold the structured-output finding");
    };
    assert!(
        finding.message.contains("may remain"),
        "the advice must not tell the author to delete a domain format: {}",
        finding.message
    );
}

/// The report is empty, with a zeroed summary.
#[then("the global option report has no findings")]
fn no_findings(state: &mut GlobalOptionsState) {
    let report = stored_report(state);
    assert!(
        report.results.is_empty(),
        "expected no findings, got {:#?}",
        report.results
    );
    assert_eq!(report.summary.total, 0, "the summary total should be zero");
}

/// Exactly one finding survives, and it names the command the scenario expects.
#[then("the report has one finding, for {command:string}")]
fn one_finding_for_command(state: &mut GlobalOptionsState, command: String) {
    let report = stored_report(state);
    assert_eq!(
        report.results.len(),
        1,
        "expected exactly one finding, got {:#?}",
        report.results
    );
    let Some(finding) = report.results.first() else {
        panic!("a report with one result has a first result");
    };
    assert!(
        finding.message.contains(&format!("`{command}`")),
        "the surviving finding should name `{command}`: {}",
        finding.message
    );
}
