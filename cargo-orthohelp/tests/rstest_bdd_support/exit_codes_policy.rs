//! Step definitions for the exit-code coverage scenarios.
//!
//! The scenarios build a compiled [`AgentContext`] in process and call the
//! public [`check_exit_codes`] rule, so they exercise the reusable API that a
//! consumer would call. Each scenario chooses one declaration shape, checks it
//! in one enforcement mode, and asserts stable machine fields and guidance
//! fragments rather than exact prose.

use cargo_orthohelp::policy::rules::exit_codes::check_exit_codes;
use cargo_orthohelp::policy::{PolicyMode, PolicyReport, PolicySeverity};
use ortho_config::agent_context::{ExitClass, ExitCode, OutputContract};
use ortho_config::{AgentCommand, AgentContext, InteractionMode, MutationEffect, RendererContract};
use rstest::fixture;
use rstest_bdd::Slot;
use rstest_bdd_macros::{ScenarioState, given, then, when};

use crate::rstest_bdd_support::behaviour::steps::StepResult;
use crate::rstest_bdd_support::step_assertions::require;

/// Scenario state for the exit-code coverage rule.
#[derive(Debug, Default, ScenarioState)]
pub struct ExitCodePolicyState {
    /// Commands under test, in declaration order.
    commands: Slot<Vec<AgentCommand>>,
    /// Report produced by the most recent check.
    report: Slot<PolicyReport>,
}

/// Provides empty state for one exit-code coverage scenario.
#[fixture]
pub fn exit_code_policy_state() -> ExitCodePolicyState {
    ExitCodePolicyState::default()
}

/// Declared classes with a generated meaning per name.
type ClassSpec = Vec<(String, String)>;

/// Ordered numeric mappings from code to class name.
type CodeSpec = Vec<(u8, String)>;

/// Builds an inert command with the supplied path, classes and codes.
fn exit_code_command(path: &str, classes: &ClassSpec, codes: &CodeSpec) -> AgentCommand {
    AgentCommand {
        path: path.split(' ').map(str::to_owned).collect(),
        summary: None,
        canonical_verb: None,
        inputs: Vec::new(),
        output_modes: Vec::new(),
        interaction_mode: InteractionMode::NonInteractive,
        mutation_effect: MutationEffect::ReadOnly,
        bypass_flag: None,
        dry_run_flag: None,
        async_submission: None,
        delivery_route: None,
        pagination: None,
        examples: Vec::new(),
        renderer: RendererContract::default(),
        output: Some(taxonomy(classes, codes)),
    }
}

/// Builds an output block from the declared class names and code pairs.
fn taxonomy(classes: &ClassSpec, codes: &CodeSpec) -> OutputContract {
    OutputContract {
        supports_json: None,
        stdout: None,
        stderr_diagnostics: None,
        exit_classes: classes
            .iter()
            .map(|(name, meaning)| ExitClass {
                name: name.clone(),
                meaning: meaning.clone(),
            })
            .collect(),
        exit_codes: codes
            .iter()
            .map(|(code, class)| {
                (
                    *code,
                    ExitCode {
                        class: class.clone(),
                    },
                )
            })
            .collect(),
    }
}

/// Parses a comma-separated class list into named declarations.
fn parse_classes(spec: &str) -> ClassSpec {
    spec.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| (name.to_owned(), format!("meaning of {name}")))
        .collect()
}

/// Parses a comma-separated `code=class` list into numeric pairs.
fn parse_codes(spec: &str) -> StepResult<CodeSpec> {
    spec.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let (code, class) = entry
                .split_once('=')
                .ok_or_else(|| format!("exit code entry `{entry}` should be code=class"))?;
            let parsed_code = code.parse::<u8>().map_err(|error| {
                format!("exit code `{code}` should be an unsigned byte: {error}")
            })?;
            Ok((parsed_code, class.trim().to_owned()))
        })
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

/// Parses a scenario severity name into its policy severity.
fn parse_severity(severity: &str) -> StepResult<PolicySeverity> {
    match severity {
        "off" => Ok(PolicySeverity::Off),
        "warn" => Ok(PolicySeverity::Warn),
        "deny" => Ok(PolicySeverity::Deny),
        other => Err(format!("unknown policy severity {other}").into()),
    }
}

/// Replaces the scenario's commands with one declaration.
fn set_single_command(
    exit_code_policy_state: &mut ExitCodePolicyState,
    path: &str,
    classes: &ClassSpec,
    codes: &CodeSpec,
) {
    exit_code_policy_state
        .commands
        .set(vec![exit_code_command(path, classes, codes)]);
}

/// Declares one command from the scenario's textual class and code lists.
fn declare_command(
    exit_code_policy_state: &mut ExitCodePolicyState,
    name: &str,
    classes: &str,
    codes: Option<&str>,
) -> StepResult<()> {
    let parsed_codes = codes.map(parse_codes).transpose()?.unwrap_or_default();
    set_single_command(
        exit_code_policy_state,
        name,
        &parse_classes(classes),
        &parsed_codes,
    );
    Ok(())
}

/// Appends one command to the scenario's declarations.
fn push_command(exit_code_policy_state: &mut ExitCodePolicyState, command: AgentCommand) {
    exit_code_policy_state
        .commands
        .get_or_insert_with(Vec::new)
        .push(command);
}

/// Builds the scenario context and runs the rule in the requested mode.
fn run_exit_code_rule(
    exit_code_policy_state: &ExitCodePolicyState,
    mode_str: &str,
) -> StepResult<()> {
    let mode = parse_mode(mode_str)?;
    let commands = exit_code_policy_state
        .commands
        .with_ref(Clone::clone)
        .ok_or("the scenario should declare a command first")?;
    let mut context = AgentContext::new("exit-code-scenario");
    context.commands = commands;
    let report = check_exit_codes(&context, mode);
    exit_code_policy_state.report.set(report);
    Ok(())
}

/// Reads the report most recently produced by a scenario step.
fn current_report(exit_code_policy_state: &ExitCodePolicyState) -> StepResult<PolicyReport> {
    exit_code_policy_state
        .report
        .with_ref(Clone::clone)
        .ok_or_else(|| "the exit-code rule should have been checked".into())
}

/// Asserts that exactly one finding has the requested code and severity.
fn assert_single_finding(
    report: &PolicyReport,
    expected_code: &str,
    expected_severity: PolicySeverity,
) -> StepResult<()> {
    require(
        report.results.len() == 1,
        format!("expected exactly one finding, got {:#?}", report.results),
    )?;
    let finding = report
        .results
        .first()
        .ok_or("a report with one result has a first result")?;
    require(
        finding.code == expected_code,
        format!("unexpected finding code {:?}", finding.code),
    )?;
    require(
        finding.rule_id == "agent-native.output.exit-codes",
        format!("unexpected rule identifier {:?}", finding.rule_id),
    )?;
    require(
        finding.severity == expected_severity,
        format!(
            "the finding severity should follow the mode: expected {expected_severity:?}, got {:?}",
            finding.severity
        ),
    )?;
    Ok(())
}

#[given("a command declaring exit classes \"{classes}\" and exit codes \"{codes}\"")]
fn exit_code_command_with_codes(
    exit_code_policy_state: &mut ExitCodePolicyState,
    classes: String,
    codes: String,
) -> StepResult<()> {
    declare_command(exit_code_policy_state, "probe", &classes, Some(&codes))
}

#[given("a command declaring exit classes \"{classes}\" and no exit codes")]
fn exit_code_command_without_codes(
    exit_code_policy_state: &mut ExitCodePolicyState,
    classes: String,
) -> StepResult<()> {
    declare_command(exit_code_policy_state, "probe", &classes, None)
}

#[given(
    "a command named \"{name}\" declaring exit classes \"{classes}\" and exit codes \"{codes}\""
)]
fn exit_code_named_command_with_codes(
    exit_code_policy_state: &mut ExitCodePolicyState,
    name: String,
    classes: String,
    codes: String,
) -> StepResult<()> {
    declare_command(exit_code_policy_state, &name, &classes, Some(&codes))
}

#[given(
    "a sibling command named \"{name}\" declaring exit classes \"{classes}\" and no exit codes"
)]
fn exit_code_sibling_without_codes(
    exit_code_policy_state: &mut ExitCodePolicyState,
    name: String,
    classes: String,
) {
    push_command(
        exit_code_policy_state,
        exit_code_command(&name, &parse_classes(&classes), &Vec::new()),
    );
}

#[given("a command declaring duplicate exit class \"{name}\"")]
fn exit_code_duplicate_class(exit_code_policy_state: &mut ExitCodePolicyState, name: String) {
    let classes = vec![
        (name.clone(), format!("meaning of {name}")),
        (name.clone(), format!("another meaning of {name}")),
    ];
    set_single_command(exit_code_policy_state, "probe", &classes, &Vec::new());
}

#[given("a command declaring an invalid exit class name")]
fn exit_code_invalid_name(exit_code_policy_state: &mut ExitCodePolicyState) {
    let classes = vec![("Bad Name".to_owned(), "meaning".to_owned())];
    set_single_command(exit_code_policy_state, "probe", &classes, &Vec::new());
}

#[given("a command declaring a blank exit class meaning")]
fn exit_code_blank_meaning(exit_code_policy_state: &mut ExitCodePolicyState) {
    let classes = vec![("ok".to_owned(), "   ".to_owned())];
    set_single_command(
        exit_code_policy_state,
        "probe",
        &classes,
        &vec![(0, "ok".to_owned())],
    );
}

#[given("a command with no output declaration for exit-code checking")]
fn exit_code_no_output(exit_code_policy_state: &mut ExitCodePolicyState) {
    let mut command = exit_code_command("probe", &Vec::new(), &Vec::new());
    command.output = None;
    exit_code_policy_state.commands.set(vec![command]);
}

#[when("the exit-code coverage rule is checked in \"{mode}\" mode")]
fn exit_code_checked(
    exit_code_policy_state: &mut ExitCodePolicyState,
    mode: String,
) -> StepResult<()> {
    run_exit_code_rule(exit_code_policy_state, &mode)
}

#[then("the exit-code report has no findings")]
fn exit_code_no_findings(exit_code_policy_state: &mut ExitCodePolicyState) -> StepResult<()> {
    let report = current_report(exit_code_policy_state)?;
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
    )?;
    Ok(())
}

#[then("exactly one exit-code \"{code}\" finding has severity \"{severity}\"")]
fn exit_code_one_finding(
    exit_code_policy_state: &mut ExitCodePolicyState,
    code: String,
    severity: String,
) -> StepResult<()> {
    let report = current_report(exit_code_policy_state)?;
    let expected = parse_severity(&severity)?;
    assert_single_finding(&report, &code, expected)
}

/// Parses a comma-separated expected class list.
fn expected_class_names(spec: &str) -> Vec<&str> {
    spec.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect()
}

#[then("the uncovered exit-code classes are \"{classes}\"")]
fn exit_code_uncovered_classes(
    exit_code_policy_state: &mut ExitCodePolicyState,
    classes: String,
) -> StepResult<()> {
    let report = current_report(exit_code_policy_state)?;
    let expected = expected_class_names(&classes);
    require(
        report.results.len() == expected.len(),
        format!(
            "expected one finding per uncovered class, got {:#?}",
            report.results
        ),
    )?;
    for (finding, name) in report.results.iter().zip(&expected) {
        require(
            finding.code == "exit_code_missing",
            format!(
                "only uncovered classes should be reported, got {:?}",
                finding.code
            ),
        )?;
        require(
            finding.rule_id == "agent-native.output.exit-codes",
            format!("unexpected rule identifier {:?}", finding.rule_id),
        )?;
        let needle = format!("`{name}`");
        require(
            finding.message.contains(&needle),
            format!(
                "finding should name uncovered class {needle}: {}",
                finding.message
            ),
        )?;
    }
    Ok(())
}
