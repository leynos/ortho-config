//! Step definitions for the observed failure diagnostics scenarios.
//!
//! The scenarios build a compiled command declaration in process, translate
//! each framed record through the public JSON adapter and call the public
//! [`check_json_diagnostics`] rule with the typed records, so they exercise
//! the same adapter-then-rule path a caller uses for real process output. Each
//! scenario chooses one taxonomy, status and record set, then checks the
//! report's stable fields and guidance.

use cargo_orthohelp::diagnostic_records::parse_record;
use cargo_orthohelp::policy::rules::exit_codes::DiagnosticRecord;
use cargo_orthohelp::policy::rules::exit_codes::check_json_diagnostics;
use cargo_orthohelp::policy::{PolicyMode, PolicyReport, PolicySeverity};
use ortho_config::agent_context::{ExitClass, ExitCode, OutputContract};
use ortho_config::{AgentCommand, InteractionMode, MutationEffect, RendererContract};
use rstest::fixture;
use rstest_bdd::Slot;
use rstest_bdd_macros::{ScenarioState, given, then, when};

use crate::rstest_bdd_support::behaviour::steps::StepResult;
use crate::rstest_bdd_support::step_assertions::require;

/// Scenario state for the exit-diagnostic rule.
#[derive(Debug, Default, ScenarioState)]
pub struct JsonDiagnosticsState {
    /// Command under test.
    command: Slot<AgentCommand>,
    /// Observed process status, if one was set.
    status: Slot<Option<i32>>,
    /// Observed raw failure records, in input order.
    records: Slot<Vec<Vec<u8>>>,
    /// Report produced by the most recent check.
    report: Slot<PolicyReport>,
}

/// Provides empty state for one exit-diagnostic scenario.
#[fixture]
pub fn json_diagnostic_state() -> JsonDiagnosticsState {
    JsonDiagnosticsState::default()
}

/// Builds the complete taxonomy used by diagnostic scenarios.
fn complete_output() -> OutputContract {
    let classes = [
        ("success", "ok"),
        ("usage", "bad invocation"),
        ("tool_failure", "a dependency failed"),
        ("io_failure", "an I/O operation failed"),
    ];
    let codes = [
        (0u8, "success"),
        (2, "usage"),
        (5, "tool_failure"),
        (6, "tool_failure"),
        (7, "io_failure"),
    ];
    OutputContract {
        supports_json: None,
        stdout: None,
        stderr_diagnostics: None,
        exit_classes: classes
            .iter()
            .map(|(name, meaning)| ExitClass {
                name: (*name).to_owned(),
                meaning: (*meaning).to_owned(),
            })
            .collect(),
        exit_codes: codes
            .iter()
            .map(|(code, class)| {
                (
                    *code,
                    ExitCode {
                        class: (*class).to_owned(),
                    },
                )
            })
            .collect(),
    }
}

/// Builds an inert command carrying an optional output block.
fn command_with(output: Option<OutputContract>) -> AgentCommand {
    AgentCommand {
        path: vec!["probe".to_owned()],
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
        output,
    }
}

/// Pushes raw record bytes onto the scenario's record list.
fn push_record(json_diagnostic_state: &mut JsonDiagnosticsState, bytes: Vec<u8>) {
    json_diagnostic_state
        .records
        .get_or_insert_with(Vec::new)
        .push(bytes);
}

/// Returns the malformed bytes for one named kind.
fn malformed_record(kind: &str) -> StepResult<Vec<u8>> {
    let bytes: &[u8] = match kind {
        "absent_class" => br#"{"code":5}"#,
        "absent_code" => br#"{"class":"tool_failure"}"#,
        "duplicate_class" => br#"{"class":"tool_failure","class":"usage","code":5}"#,
        "duplicate_code" => br#"{"class":"tool_failure","code":5,"code":5}"#,
        "null_class" => br#"{"class":null,"code":5}"#,
        "null_code" => br#"{"class":"tool_failure","code":null}"#,
        "array" => b"[]",
        "null" => b"null",
        "trailing_json" => br#"{"class":"tool_failure","code":5} {"other":1}"#,
        "invalid_utf8" => b"{\"class\":\"\xff\",\"code\":5}",
        "invalid_utf8_ignored_message" => {
            b"{\"class\":\"tool_failure\",\"code\":5,\"message\":\"\xff\"}"
        }
        "numeric_string_code" => br#"{"class":"tool_failure","code":"5"}"#,
        "float_code" => br#"{"class":"tool_failure","code":5.0}"#,
        "negative_code" => br#"{"class":"tool_failure","code":-1}"#,
        "oversized_code" => br#"{"class":"tool_failure","code":256}"#,
        other => return Err(format!("unknown malformed record kind {other}").into()),
    };
    Ok(bytes.to_vec())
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

#[given("a command declaring the complete exit-code taxonomy for diagnostics")]
fn exit_diagnostic_complete_command(json_diagnostic_state: &mut JsonDiagnosticsState) {
    json_diagnostic_state
        .command
        .set(command_with(Some(complete_output())));
}

#[given("a command with no exit-code taxonomy for diagnostics")]
fn exit_diagnostic_no_command_taxonomy(json_diagnostic_state: &mut JsonDiagnosticsState) {
    json_diagnostic_state.command.set(command_with(None));
}

#[given("the observed process status is {status:i32}")]
fn exit_diagnostic_status(json_diagnostic_state: &mut JsonDiagnosticsState, status: i32) {
    json_diagnostic_state.status.set(Some(status));
}

#[given("the observed process status is missing")]
fn exit_diagnostic_missing_status(json_diagnostic_state: &mut JsonDiagnosticsState) {
    json_diagnostic_state.status.set(None);
}

#[given("a valid failure record for class \"{class}\" and code {code:u8}")]
fn exit_diagnostic_valid_record(
    json_diagnostic_state: &mut JsonDiagnosticsState,
    class: String,
    code: u8,
) {
    push_record(
        json_diagnostic_state,
        format!("{{\"class\":\"{class}\",\"code\":{code}}}").into_bytes(),
    );
}

#[given("a valid failure record for class \"{class}\" and code {code:u8} with a localized message")]
fn exit_diagnostic_localized_record(
    json_diagnostic_state: &mut JsonDiagnosticsState,
    class: String,
    code: u8,
) {
    push_record(
        json_diagnostic_state,
        format!(
            "{{\"class\":\"{class}\",\"code\":{code},\"message\":\"a localized explanation\"}}"
        )
        .into_bytes(),
    );
}

#[given("a malformed failure record of kind \"{kind}\"")]
fn exit_diagnostic_malformed_record(
    json_diagnostic_state: &mut JsonDiagnosticsState,
    kind: String,
) -> StepResult<()> {
    let bytes = malformed_record(&kind)?;
    push_record(json_diagnostic_state, bytes);
    Ok(())
}

#[given("a failure record carrying the secret sentinel")]
fn exit_diagnostic_secret_record(json_diagnostic_state: &mut JsonDiagnosticsState) {
    push_record(
        json_diagnostic_state,
        br#"{"class":"SECRET_SENTINEL_9f3a7c","code":5,"message":"SECRET_SENTINEL_9f3a7c"}"#
            .to_vec(),
    );
}

#[given("no failure records are supplied")]
fn exit_diagnostic_no_records(json_diagnostic_state: &mut JsonDiagnosticsState) {
    json_diagnostic_state.records.set(Vec::new());
}

#[when("the exit diagnostic rule is checked in \"{mode}\" mode")]
fn exit_diagnostic_checked(
    json_diagnostic_state: &mut JsonDiagnosticsState,
    mode: String,
) -> StepResult<()> {
    let policy_mode = parse_mode(&mode)?;
    let command = json_diagnostic_state
        .command
        .with_ref(Clone::clone)
        .ok_or("the scenario should declare a command first")?;
    let status = json_diagnostic_state
        .status
        .with_ref(|value| *value)
        .unwrap_or(None);
    let records = json_diagnostic_state
        .records
        .with_ref(Clone::clone)
        .unwrap_or_default();
    let typed: Vec<DiagnosticRecord> = records.iter().map(|bytes| parse_record(bytes)).collect();
    json_diagnostic_state.report.set(check_json_diagnostics(
        &command,
        status,
        &typed,
        policy_mode,
    ));
    Ok(())
}

#[then("the exit diagnostic report has no findings")]
fn exit_diagnostic_no_findings(json_diagnostic_state: &mut JsonDiagnosticsState) -> StepResult<()> {
    let report = json_diagnostic_state
        .report
        .with_ref(Clone::clone)
        .ok_or("the exit diagnostic rule should have been checked")?;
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

#[then("exactly one exit-diagnostic \"{code}\" finding has severity \"{severity}\"")]
fn exit_diagnostic_one_finding(
    json_diagnostic_state: &mut JsonDiagnosticsState,
    code: String,
    severity: String,
) -> StepResult<()> {
    let report = json_diagnostic_state
        .report
        .with_ref(Clone::clone)
        .ok_or("the exit diagnostic rule should have been checked")?;
    let expected = parse_severity(&severity)?;
    require(
        report.results.len() == 1,
        format!("expected exactly one finding, got {:#?}", report.results),
    )?;
    let finding = report
        .results
        .first()
        .ok_or("a report with one result has a first result")?;
    require(
        finding.code == code,
        format!("unexpected finding code {:?}", finding.code),
    )?;
    require(
        finding.rule_id == "agent-native.output.json-diagnostics",
        format!("unexpected rule identifier {:?}", finding.rule_id),
    )?;
    require(
        finding.severity == expected,
        format!(
            "the finding severity should follow the mode: expected {expected:?}, got {:?}",
            finding.severity
        ),
    )?;
    require(
        report.summary.total == 1,
        format!(
            "the summary total should be one, got {}",
            report.summary.total
        ),
    )?;
    Ok(())
}

#[then("the exit diagnostic report has {count:usize} \"{code}\" findings")]
fn exit_diagnostic_many_findings(
    json_diagnostic_state: &mut JsonDiagnosticsState,
    count: usize,
    code: String,
) -> StepResult<()> {
    let report = json_diagnostic_state
        .report
        .with_ref(Clone::clone)
        .ok_or("the exit diagnostic rule should have been checked")?;
    require(
        report.results.len() == count,
        format!("expected {count} findings, got {:#?}", report.results),
    )?;
    for finding in &report.results {
        require(
            finding.code == code,
            format!("unexpected finding code {:?}", finding.code),
        )?;
        require(
            finding.rule_id == "agent-native.output.json-diagnostics",
            format!("unexpected rule identifier {:?}", finding.rule_id),
        )?;
    }
    Ok(())
}

#[then("the exit diagnostic finding names record index {index:usize}")]
fn exit_diagnostic_index(
    json_diagnostic_state: &mut JsonDiagnosticsState,
    index: usize,
) -> StepResult<()> {
    let report = json_diagnostic_state
        .report
        .with_ref(Clone::clone)
        .ok_or("the exit diagnostic rule should have been checked")?;
    require(
        report.results.len() == 1,
        format!("expected exactly one finding, got {:#?}", report.results),
    )?;
    let message = report
        .results
        .first()
        .map_or("", |finding| finding.message.as_str());
    require(
        message.contains(&format!("failure record {index}")),
        format!("the finding should name record index {index}: {message}"),
    )?;
    Ok(())
}

#[then("the serialized exit diagnostic report does not contain the secret sentinel")]
fn exit_diagnostic_secret_absent(
    json_diagnostic_state: &mut JsonDiagnosticsState,
) -> StepResult<()> {
    let report = json_diagnostic_state
        .report
        .with_ref(Clone::clone)
        .ok_or("the exit diagnostic rule should have been checked")?;
    let serialized = serde_json::to_string(&report)?;
    require(
        !serialized.contains("SECRET_SENTINEL_9f3a7c"),
        "the sentinel must never reach serialized findings",
    )?;
    Ok(())
}
