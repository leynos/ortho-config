//! Truth table and negative controls for the observed diagnostics rule.
//!
//! The expectations restate ADR-0041, A3 and `docs/agent-native-cli-design.md`
//! §6.2.2: a record is checked only when the observation is checkable, a
//! malformed record is invalid, a well-formed disagreement is a mismatch, and
//! untrusted record text never reaches a finding.

use insta::assert_snapshot;
use ortho_config::AgentCommand;
use ortho_config::agent_context::OutputContract;
use rstest::rstest;

use super::super::exit_codes_tests::{command_with_output, taxonomy};
use super::{DiagnosticRecord, FailureRecord, check_json_diagnostics};
use crate::diagnostic_records::parse_record;
use crate::policy::{PolicyMode, PolicyReport, PolicySeverity, Vocabulary};

/// Builds a complete taxonomy with aliases and an unmapped status gap.
///
/// Code `5` and its alias `6` both map to `tool_failure`; code `7` maps to
/// `io_failure`; codes `0` and `2` map to `success` and `usage`; status `9` is
/// deliberately unmapped.
fn complete_output() -> OutputContract {
    taxonomy(
        &[
            ("success", "ok"),
            ("usage", "bad"),
            ("tool_failure", "tool failed"),
            ("io_failure", "io failed"),
        ],
        &[
            (0, "success"),
            (2, "usage"),
            (5, "tool_failure"),
            (6, "tool_failure"),
            (7, "io_failure"),
        ],
    )
}

/// Wraps the complete taxonomy in one inert command.
fn complete_command() -> AgentCommand {
    command_with_output(&["probe"], Some(complete_output()))
}

/// Runs the rule over one command, status and framed records.
///
/// The JSON adapter classifies each record before the rule runs, so the table
/// tests exercise the same boundary a caller crosses.
fn check(
    command: &AgentCommand,
    status: Option<i32>,
    records: &[&[u8]],
    mode: PolicyMode,
) -> PolicyReport {
    let typed: Vec<DiagnosticRecord> = records.iter().map(|bytes| parse_record(bytes)).collect();
    check_json_diagnostics(command, status, &typed, mode)
}

/// Asserts one report holds exactly the expected finding codes in order.
fn assert_codes(report: &PolicyReport, mode: PolicyMode, expected: &[&str]) {
    assert_eq!(
        report.results.len(),
        expected.len(),
        "expected {} findings in {mode} mode, got {:#?}",
        expected.len(),
        report.results
    );
    let severity = match mode {
        PolicyMode::Warn => PolicySeverity::Warn,
        _ => PolicySeverity::Deny,
    };
    for (finding, code) in report.results.iter().zip(expected.iter().copied()) {
        assert_eq!(
            finding.rule_id, "agent-native.output.json-diagnostics",
            "the stable rule identifier is part of the contract"
        );
        assert_eq!(&finding.code, code, "unexpected finding code");
        assert_eq!(
            finding.severity, severity,
            "severity must follow the enforcement mode"
        );
        assert!(finding.location.is_none(), "location must stay absent");
    }
    assert_eq!(report.summary.total, expected.len(), "summary total");
}

/// A matching record is clean in warn and deny modes, and every report is
/// self-describing.
#[rstest]
#[case(PolicyMode::Warn)]
#[case(PolicyMode::Deny)]
fn matching_record_is_clean(#[case] mode: PolicyMode) {
    let record: &[u8] = br#"{"class":"tool_failure","code":5}"#;
    let report = check(&complete_command(), Some(5), &[record], mode);
    assert!(
        report.results.is_empty(),
        "expected no findings: {:#?}",
        report.results
    );
    assert_eq!(report.mode, mode, "the report echoes the mode");
    assert_eq!(
        report.vocabulary,
        Vocabulary::canonical(),
        "canonical vocabulary"
    );
}

/// An alias status is clean when the record repeats the alias code and the
/// class that code maps to.
#[rstest]
#[case(PolicyMode::Warn)]
#[case(PolicyMode::Deny)]
fn alias_status_matching_record_is_clean(#[case] mode: PolicyMode) {
    let record: &[u8] = br#"{"class":"tool_failure","code":6}"#;
    let report = check(&complete_command(), Some(6), &[record], mode);
    assert!(
        report.results.is_empty(),
        "status 6 maps to `tool_failure`, so a matching record should be clean: {:#?}",
        report.results
    );
}

/// Every well-formed disagreement is a mismatch, including a wrong class or
/// code at an alias status and a status with no mapping.
#[rstest]
#[case::wrong_class(5, br#"{"class":"usage","code":5}"#.as_slice())]
#[case::wrong_code(5, br#"{"class":"tool_failure","code":6}"#.as_slice())]
#[case::alias_status_wrong_class(6, br#"{"class":"usage","code":6}"#.as_slice())]
#[case::alias_status_wrong_code(6, br#"{"class":"tool_failure","code":5}"#.as_slice())]
#[case::valid_pair_for_another_status(5, br#"{"class":"usage","code":2}"#.as_slice())]
#[case::unmapped_status(9, br#"{"class":"usage","code":9}"#.as_slice())]
fn well_formed_disagreement_is_a_mismatch(#[case] status: i32, #[case] record: &[u8]) {
    let report = check(
        &complete_command(),
        Some(status),
        &[record],
        PolicyMode::Warn,
    );
    assert_codes(&report, PolicyMode::Warn, &["json_diagnostic_mismatch"]);
}

/// Every listed malformed shape is invalid, and no record text is echoed.
#[rstest]
#[case::empty(b"".as_slice())]
#[case::array(b"[]".as_slice())]
#[case::null(b"null".as_slice())]
#[case::string(b"\"text\"".as_slice())]
#[case::missing_class(br#"{"code":5}"#.as_slice())]
#[case::missing_code(br#"{"class":"tool_failure"}"#.as_slice())]
#[case::duplicate_class(br#"{"class":"tool_failure","class":"usage","code":5}"#.as_slice())]
#[case::duplicate_code(br#"{"class":"tool_failure","code":5,"code":5}"#.as_slice())]
#[case::null_class(br#"{"class":null,"code":5}"#.as_slice())]
#[case::null_code(br#"{"class":"tool_failure","code":null}"#.as_slice())]
#[case::numeric_string_code(br#"{"class":"tool_failure","code":"5"}"#.as_slice())]
#[case::float_code(br#"{"class":"tool_failure","code":5.0}"#.as_slice())]
#[case::negative_code(br#"{"class":"tool_failure","code":-1}"#.as_slice())]
#[case::oversized_code(br#"{"class":"tool_failure","code":256}"#.as_slice())]
#[case::huge_code(br#"{"class":"tool_failure","code":99999999999999999999}"#.as_slice())]
#[case::trailing_json(br#"{"class":"tool_failure","code":5} {"other":1}"#.as_slice())]
#[case::invalid_utf8(b"{\"class\":\"\xff\",\"code\":5}".as_slice())]
#[case::invalid_utf8_ignored_message(
    b"{\"class\":\"tool_failure\",\"code\":5,\"message\":\"\xff\"}".as_slice()
)]
#[case::invalid_utf8_nested(b"{\"class\":\"tool_failure\",\"code\":5,\"detail\":{\"note\":\"\xff\"}}".as_slice())]
#[case::invalid_utf8_unknown_key(b"{\"class\":\"tool_failure\",\"code\":5,\"\xff\":1}".as_slice())]
fn malformed_record_is_invalid(#[case] record: &[u8]) {
    let report = check(&complete_command(), Some(5), &[record], PolicyMode::Deny);
    assert_codes(&report, PolicyMode::Deny, &["json_diagnostic_invalid"]);
    let message = report.results.first().map_or("", |f| f.message.as_str());
    assert!(
        !message.contains("tool_failure"),
        "message must not echo record field text: {message}"
    );
    assert!(
        !message.contains("99999999999999999999"),
        "message must not echo oversized numbers: {message}"
    );
}

/// Extra localized fields are accepted and do not change the verdict.
#[test]
fn extra_localized_fields_leave_the_verdict_unchanged() {
    let plain: &[u8] = br#"{"class":"tool_failure","code":5}"#;
    let localized: &[u8] =
        br#"{"class":"tool_failure","code":5,"message":"a localized sentence","detail":{"nested":true}}"#;
    let first = check(&complete_command(), Some(5), &[plain], PolicyMode::Deny);
    let second = check(&complete_command(), Some(5), &[localized], PolicyMode::Deny);
    assert!(first.results.is_empty(), "the plain record is clean");
    assert_eq!(
        first.results, second.results,
        "localized text must not matter"
    );
}

/// The rule runs on typed records alone, without any JSON fixture.
///
/// A parsed record that matches is clean, a parsed record that disagrees is a
/// mismatch, and a record marked malformed by the adapter is invalid; none of
/// these need the JSON wire format to reach the rule.
#[test]
fn typed_records_run_without_a_json_fixture() {
    let command = complete_command();
    let clean = [DiagnosticRecord::Parsed(FailureRecord {
        class: "tool_failure".to_owned(),
        code: 5,
    })];
    let no_findings = check_json_diagnostics(&command, Some(5), &clean, PolicyMode::Deny);
    assert!(
        no_findings.results.is_empty(),
        "a matching typed record should be clean: {:#?}",
        no_findings.results
    );

    let wrong = [DiagnosticRecord::Parsed(FailureRecord {
        class: "usage".to_owned(),
        code: 5,
    })];
    let mismatch = check_json_diagnostics(&command, Some(5), &wrong, PolicyMode::Deny);
    assert_codes(&mismatch, PolicyMode::Deny, &["json_diagnostic_mismatch"]);

    let malformed = [DiagnosticRecord::Malformed];
    let invalid = check_json_diagnostics(&command, Some(5), &malformed, PolicyMode::Deny);
    assert_codes(&invalid, PolicyMode::Deny, &["json_diagnostic_invalid"]);
}

/// The JSON adapter classifies a record into typed fields or malformed.
///
/// Parsed records carry the decoded class and byte code, an unknown member is
/// ignored, and every malformed shape becomes `Malformed`; a duplicate member
/// is rejected before any generic value could collapse it.
#[test]
fn json_adapter_classifies_records() {
    assert_eq!(
        parse_record(br#"{"class":"tool_failure","code":5}"#),
        DiagnosticRecord::Parsed(FailureRecord {
            class: "tool_failure".to_owned(),
            code: 5,
        }),
        "a plain record should decode to the typed fields"
    );
    assert_eq!(
        parse_record(br#"{"class":"usage","code":2,"message":"localized"}"#),
        DiagnosticRecord::Parsed(FailureRecord {
            class: "usage".to_owned(),
            code: 2,
        }),
        "an unknown localized member should be ignored"
    );
    for malformed in [
        b"".as_slice(),
        b"[]".as_slice(),
        br#"{"class":"tool_failure","code":5,"code":5}"#.as_slice(),
        br#"{"class":"tool_failure"}"#.as_slice(),
        br#"{"class":"tool_failure","code":256}"#.as_slice(),
    ] {
        assert_eq!(
            parse_record(malformed),
            DiagnosticRecord::Malformed,
            "a malformed record must be marked without echoing its bytes: {:?}",
            String::from_utf8_lossy(malformed)
        );
    }
}

/// A bad second record after a good first yields one finding at index 2.
#[test]
fn second_bad_record_reports_index_two_only() {
    let first: &[u8] = br#"{"class":"tool_failure","code":5}"#;
    let second: &[u8] = br#"{"class":"usage","code":5}"#;
    let report = check(
        &complete_command(),
        Some(5),
        &[first, second],
        PolicyMode::Deny,
    );
    assert_codes(&report, PolicyMode::Deny, &["json_diagnostic_mismatch"]);
    let message = report.results.first().map_or("", |f| f.message.as_str());
    assert!(
        message.contains("failure record 2"),
        "the finding must name the one-based index: {message}"
    );
}

/// Secrets in record text never reach serialized findings.
#[test]
fn secret_sentinel_never_reaches_serialized_findings() {
    let sentinel = "SECRET_SENTINEL_9f3a7c";
    let record = format!("{{\"class\":\"{sentinel}\",\"code\":5,\"message\":\"{sentinel}\"}}");
    let report = check(
        &complete_command(),
        Some(5),
        &[record.as_bytes()],
        PolicyMode::Deny,
    );
    let serialized = serde_json::to_string(&report).expect("serialize the report");
    assert!(
        !serialized.contains(sentinel),
        "the sentinel must not appear in findings: {serialized}"
    );
    assert_codes(&report, PolicyMode::Deny, &["json_diagnostic_mismatch"]);
}

/// Builds one uncheckable observation case from its name.
fn uncheckable_case(case: &str) -> (AgentCommand, Option<i32>, Vec<&'static [u8]>) {
    let command = complete_command();
    let good: &'static [u8] = br#"{"class":"tool_failure","code":5}"#;
    match case {
        "no_taxonomy" => (command_with_output(&["probe"], None), Some(5), vec![good]),
        "empty_taxonomy" => (
            command_with_output(&["probe"], Some(taxonomy(&[], &[]))),
            Some(5),
            vec![good],
        ),
        "empty_mapping" => (
            command_with_output(&["probe"], Some(taxonomy(&[("usage", "bad")], &[]))),
            Some(5),
            vec![good],
        ),
        "invalid_taxonomy" => (
            command_with_output(
                &["probe"],
                Some(taxonomy(&[("usage", "bad")], &[(5, "ghost")])),
            ),
            Some(5),
            vec![good],
        ),
        "missing_status" => (command, None, vec![good]),
        "zero_status" => (command, Some(0), vec![good]),
        "status_261" => (command, Some(261), vec![good]),
        "negative_status" => (command, Some(-1), vec![good]),
        _ => (command, Some(5), Vec::new()),
    }
}

/// Every uncheckable observation yields one uncheckable finding and never a
/// record-level verdict.
#[rstest]
#[case::no_taxonomy("no_taxonomy")]
#[case::empty_taxonomy("empty_taxonomy")]
#[case::empty_mapping("empty_mapping")]
#[case::invalid_taxonomy("invalid_taxonomy")]
#[case::missing_status("missing_status")]
#[case::zero_status("zero_status")]
#[case::status_261("status_261")]
#[case::negative_status("negative_status")]
#[case::no_records("no_records")]
fn uncheckable_observation_reports_once(#[case] case: &str) {
    let (command, status, records) = uncheckable_case(case);
    let report = check(&command, status, &records, PolicyMode::Deny);
    assert_codes(&report, PolicyMode::Deny, &["json_diagnostic_uncheckable"]);
}

/// Off mode skips malformed input and every uncheckable shape entirely.
#[test]
fn off_mode_skips_malformed_input() {
    let bad: &[u8] = b"{\xff not json";
    let report = check(&complete_command(), None, &[bad], PolicyMode::Off);
    assert!(report.results.is_empty(), "off mode reports nothing");
    assert_eq!(report.mode, PolicyMode::Off, "mode is echoed");
}

/// Lock a representative report snapshot for each enforcement mode.
#[rstest]
#[case::off(PolicyMode::Off)]
#[case::warn(PolicyMode::Warn)]
#[case::deny(PolicyMode::Deny)]
fn json_diagnostic_report_snapshots_lock_each_mode(#[case] mode: PolicyMode) {
    let first: &[u8] = br#"{"class":"tool_failure","code":5}"#;
    let second: &[u8] = br#"{"class":"usage","code":5}"#;
    let report = check(&complete_command(), Some(5), &[first, second], mode);
    let json = serde_json::to_string_pretty(&report).expect("serialize the report");
    assert_snapshot!(format!("json_diagnostic_report__{mode}"), json);
}
