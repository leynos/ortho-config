//! Exit-code mapping decoding on the tolerant agent-context wire.
//!
//! The documented class list stays lenient here, but the numeric map is
//! strict about its shape: keys must be canonical decimal codes, duplicate
//! keys (including escaped spellings of the same text) are rejected before a
//! decoded map can overwrite one of them, and an entry must carry exactly one
//! string `class` member. Unknown future members stay tolerated.

use rstest::rstest;
use serde_json::{Value, json};

use super::*;

/// Decodes a one-command context and returns its output contract.
fn decode_output(output: &Value) -> OutputContract {
    let context: AgentContext = serde_json::from_value(json!({
        "schema_version": "1",
        "kind": "wire-cli.agent_context",
        "package": "wire-cli",
        "commands": [{"path": ["wire-cli"], "output": output}]
    }))
    .expect("fixture context should decode");
    context
        .commands
        .first()
        .and_then(|command| command.output.clone())
        .expect("fixture command should carry an output block")
}

/// Decodes a contract from raw JSON text so duplicate keys survive parsing.
fn try_decode_raw(output_fragment: &str) -> Result<AgentContext, serde_json::Error> {
    let raw = format!(
        r#"{{"schema_version":"1","kind":"wire-cli.agent_context","package":"wire-cli","commands":[{{"path":["wire-cli"],"output":{output_fragment}}}]}}"#
    );
    serde_json::from_str(&raw)
}

/// Decodes raw JSON and returns the rejection message, failing if it is accepted.
fn rejection_message(output_fragment: &str, reason: &str) -> String {
    match try_decode_raw(output_fragment) {
        Ok(_) => panic!("{reason}"),
        Err(error) => error.to_string(),
    }
}

/// A mapping decodes in numeric order and preserves class text.
#[test]
fn exit_codes_decode_in_numeric_order() {
    let output = decode_output(&json!({
        "exit_codes": {
            "5": {"class": "external_tool_failure"},
            "0": {"class": "success"},
            "2": {"class": "usage"}
        }
    }));

    let entries = output
        .exit_codes
        .iter()
        .map(|(code, record)| (*code, record.class.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        entries,
        [(0, "success"), (2, "usage"), (5, "external_tool_failure"),],
        "mappings should decode in numeric order"
    );
}

/// Missing and empty maps decode as empty and serialize omitted.
#[test]
fn absent_and_empty_exit_codes_decode_as_empty() {
    let absent = decode_output(&json!({"supports_json": true}));
    assert!(
        absent.exit_codes.is_empty(),
        "an absent map should decode as empty"
    );
    let empty = decode_output(&json!({"exit_codes": {}}));
    assert!(
        empty.exit_codes.is_empty(),
        "an empty map should decode as empty"
    );
    let encoded = serde_json::to_value(&empty).expect("contract should encode");
    assert!(
        encoded.get("exit_codes").is_none(),
        "an empty map should serialise omitted, got: {encoded}"
    );
}

/// An explicit `null` map is rejected rather than read as empty.
#[test]
fn null_exit_codes_map_is_rejected() {
    let error = rejection_message(r#"{"exit_codes":null}"#, "a null map must be rejected");
    assert!(
        error.contains("invalid type: null"),
        "a null map must fail as a type error, got: {error}"
    );
}

/// Non-canonical key spellings are rejected on the wire too.
#[rstest]
#[case::leading_zero("02")]
#[case::plus_sign("+2")]
#[case::negative("-1")]
#[case::above_byte("256")]
fn non_canonical_keys_are_rejected(#[case] key: &str) {
    let raw = format!(r#"{{"exit_codes":{{"{key}":{{"class":"usage"}}}}}}"#);
    let error = rejection_message(&raw, "a non-canonical key must be rejected");
    assert!(
        error.contains("invalid exit code key"),
        "expected an invalid-key diagnostic, got: {error}"
    );
}

/// Duplicate keys and escaped equivalents are rejected on the wire.
#[rstest]
#[case::plain_duplicate(r#"{"exit_codes":{"2":{"class":"usage"},"2":{"class":"usage"}}}"#)]
#[case::escaped_equivalent(r#"{"exit_codes":{"2":{"class":"usage"},"\u0032":{"class":"usage"}}}"#)]
fn duplicate_keys_are_rejected(#[case] output_fragment: &str) {
    let error = rejection_message(output_fragment, "a duplicate number must be rejected");
    assert!(
        error.contains("duplicate exit code `2`"),
        "expected a duplicate-code diagnostic, got: {error}"
    );
}

/// A missing, null, or wrongly typed `class` member is rejected.
#[rstest]
#[case::missing(r#"{"0":{}}"#, "missing field `class`")]
#[case::null(r#"{"0":{"class":null}}"#, "invalid type: null")]
#[case::number(r#"{"0":{"class":9}}"#, "invalid type: integer")]
fn malformed_code_records_are_rejected(#[case] body: &str, #[case] needle: &str) {
    let raw = format!(r#"{{"exit_codes":{body}}}"#);
    let error = rejection_message(&raw, "a malformed record must be rejected");
    assert!(
        error.contains(needle),
        "expected diagnostic containing {needle:?}, got: {error}"
    );
}

/// A repeated `class` member inside one record is rejected.
#[test]
fn repeated_class_member_is_rejected() {
    let error = rejection_message(
        r#"{"exit_codes":{"0":{"class":"a","class":"b"}}}"#,
        "a repeated class member must be rejected",
    );
    assert!(
        error.contains("duplicate field `class`"),
        "expected a duplicate-field diagnostic, got: {error}"
    );
}

/// Unrelated future members inside a record are ignored.
#[test]
fn future_record_members_are_tolerated() {
    let output = decode_output(&json!({
        "exit_codes": {"0": {"class": "success", "since": "1.0"}}
    }));
    assert!(
        output
            .exit_codes
            .get(&0)
            .is_some_and(|record| record.class == "success"),
        "an unrelated future member must not discard the mapping: {:?}",
        output.exit_codes
    );
}

/// The contract round trips with classes, codes, and unknown stdout intact.
#[test]
fn contract_round_trips_with_exit_codes() {
    let contract = OutputContract {
        supports_json: Some(true),
        stdout: Some(StdoutPurpose::Unknown),
        stderr_diagnostics: Some(true),
        exit_classes: vec![ExitClass {
            name: "usage".to_owned(),
            meaning: "The invocation was invalid".to_owned(),
        }],
        exit_codes: std::collections::BTreeMap::from([(
            2,
            ExitCode {
                class: "usage".to_owned(),
            },
        )]),
    };
    let encoded = serde_json::to_value(&contract).expect("contract should encode");
    let decoded: OutputContract =
        serde_json::from_value(encoded.clone()).expect("encoded contract should decode");
    assert_eq!(
        decoded, contract,
        "the contract should round trip unchanged: {encoded}"
    );
}
