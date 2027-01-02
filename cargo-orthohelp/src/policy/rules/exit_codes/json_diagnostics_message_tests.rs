//! Sentinel tests proving observed findings never echo untrusted text.
//!
//! ADR-0041 requires observed-diagnostic finding messages to name only the
//! one-based index and the expected relation: never raw diagnostics, untrusted
//! field text, secrets, or paths. A hand-built context can carry an arbitrary
//! command path and a grammar-valid but sensitive declared class name, so
//! these tests place sentinels in both and assert that the serialized report
//! never contains either.

use ortho_config::agent_context::OutputContract;

use super::super::exit_codes_tests::{command_with_output, taxonomy};
use super::check_json_diagnostics;
use crate::diagnostic_records::parse_record;
use crate::policy::{PolicyMode, PolicyReport};

/// Sentinel standing in for a sensitive command path.
const PATH_SENTINEL: &str = "SECRET_PATH_9f3a7c";

/// Sentinel standing in for a secret-shaped declared class name. It matches
/// the protocol grammar `[a-z][a-z0-9_]*`, so a rule that echoed grammar-valid
/// declared classes would leak it.
const CLASS_SENTINEL: &str = "sk_live_secret_4b8e2d";

/// Builds the complete taxonomy used by the message-safety cases.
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

/// Serializes the report and returns it as a string.
fn serialized(report: &PolicyReport) -> String {
    serde_json::to_string(report).expect("the report should serialize")
}

/// A sensitive command path never reaches a serialized finding.
///
/// The command path is echoed by other policy rules, so the observed rule must
/// deliberately omit it from every message category.
#[rstest::rstest]
#[case::wrong_class(Some(5), br#"{"class":"usage","code":5}"#.as_slice())]
#[case::wrong_code(Some(5), br#"{"class":"tool_failure","code":6}"#.as_slice())]
#[case::unmapped_status(Some(9), br#"{"class":"usage","code":9}"#.as_slice())]
#[case::malformed(Some(5), b"{\xff not json".as_slice())]
#[case::uncheckable(None, br#"{"class":"tool_failure","code":5}"#.as_slice())]
fn command_path_sentinel_never_reaches_serialized_findings(
    #[case] status: Option<i32>,
    #[case] record: &[u8],
) {
    let command = command_with_output(&[PATH_SENTINEL], Some(complete_output()));
    let records = [parse_record(record)];
    let report = check_json_diagnostics(&command, status, &records, PolicyMode::Deny);
    let text = serialized(&report);
    assert!(
        !text.contains(PATH_SENTINEL),
        "the command path sentinel must not reach findings: {text}"
    );
    assert!(
        !report.results.is_empty(),
        "each case should report a finding"
    );
}

/// A sensitive declared class name never reaches a serialized finding.
///
/// The class name is grammar-valid, so a rule that echoed declared classes
/// would leak it in the wrong-class message.
#[test]
fn declared_class_sentinel_never_reaches_serialized_findings() {
    let output = taxonomy(
        &[
            ("usage", "invalid invocation"),
            (CLASS_SENTINEL, "sensitive declared class"),
        ],
        &[(2, "usage"), (5, CLASS_SENTINEL)],
    );
    let command = command_with_output(&["probe"], Some(output));
    let records = [parse_record(br#"{"class":"usage","code":5}"#)];
    let report = check_json_diagnostics(&command, Some(5), &records, PolicyMode::Deny);
    let text = serialized(&report);
    assert!(
        !text.contains(CLASS_SENTINEL),
        "the declared class sentinel must not reach findings: {text}"
    );
    assert_eq!(
        report.results.first().map(|finding| finding.code.as_str()),
        Some("json_diagnostic_mismatch"),
        "the wrong-class case should be a mismatch: {text}"
    );
}

/// A sensitive class name in the record never reaches a serialized finding.
#[test]
fn record_class_sentinel_never_reaches_serialized_findings() {
    let command = command_with_output(&["probe"], Some(complete_output()));
    let record = format!("{{\"class\":\"{CLASS_SENTINEL}\",\"code\":5}}");
    let records = [parse_record(record.as_bytes())];
    let report = check_json_diagnostics(&command, Some(5), &records, PolicyMode::Deny);
    let text = serialized(&report);
    assert!(
        !text.contains(CLASS_SENTINEL),
        "the record class sentinel must not reach findings: {text}"
    );
    assert_eq!(
        report.results.first().map(|finding| finding.code.as_str()),
        Some("json_diagnostic_mismatch"),
        "the wrong class should be a mismatch: {text}"
    );
}

/// An uncheckable observation still omits the command path.
#[test]
fn uncheckable_observation_omits_the_command_path() {
    let command = command_with_output(&[PATH_SENTINEL], None);
    let records = [parse_record(br#"{"class":"tool_failure","code":5}"#)];
    let report = check_json_diagnostics(&command, Some(5), &records, PolicyMode::Deny);
    let text = serialized(&report);
    assert!(
        !text.contains(PATH_SENTINEL),
        "a missing taxonomy must not leak the command path: {text}"
    );
    assert_eq!(
        report.results.first().map(|finding| finding.code.as_str()),
        Some("json_diagnostic_uncheckable"),
        "a missing taxonomy should be uncheckable: {text}"
    );
}

/// A wrong-code mismatch never echoes the code the record reported.
///
/// The message names only the observed status, the record index and the
/// expected relation, matching the contract for every other category.
#[test]
fn wrong_code_finding_never_echoes_the_reported_code() {
    let command = command_with_output(&["probe"], Some(complete_output()));
    let records = [parse_record(br#"{"class":"tool_failure","code":6}"#)];
    let report = check_json_diagnostics(&command, Some(5), &records, PolicyMode::Deny);
    let finding = report
        .results
        .first()
        .expect("a wrong code should produce one finding");
    assert_eq!(
        finding.code, "json_diagnostic_mismatch",
        "a wrong code should be a mismatch: {finding:#?}"
    );
    assert!(
        finding.message.contains("status 5"),
        "the message should name the observed status: {}",
        finding.message
    );
    assert!(
        finding.message.contains("failure record 1"),
        "the message should name the one-based index: {}",
        finding.message
    );
    assert!(
        !finding.message.contains('6'),
        "the message must not echo the reported code 6: {}",
        finding.message
    );
}
