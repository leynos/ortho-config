//! Unit tests for CSV environment-variable parsing and failure causes.
//!
//! These cases pin the value-parsing defaults and the cause carried by the
//! defensive nesting failure. The process-backed telemetry path is covered end
//! to end by `tests/merge_telemetry.rs`, which can clear the child environment.

use super::*;
use figment::value::{Tag, Value};
use rstest::rstest;

#[rstest]
#[case("true", Value::Bool(Tag::Default, true))]
#[case("false", Value::Bool(Tag::Default, false))]
#[case("TRUE", Value::Bool(Tag::Default, true))]
#[case("FALSE", Value::Bool(Tag::Default, false))]
#[case("True", Value::Bool(Tag::Default, true))]
#[case("False", Value::Bool(Tag::Default, false))]
fn parse_scalar_handles_boolean_strings(#[case] input: &str, #[case] expected: Value) {
    assert_eq!(
        CsvEnv::parse_scalar(input),
        expected,
        "case-insensitive boolean literal {input:?} must parse as a boolean"
    );
}

#[rstest]
#[case("hello")]
#[case("some_value")]
fn parse_scalar_falls_back_to_string(#[case] input: &str) {
    assert_eq!(
        CsvEnv::parse_scalar(input),
        Value::from(input.to_owned()),
        "a non-structured scalar must be preserved as a string"
    );
}

/// The nesting helper's defensive branch.
///
/// No builder configuration emits a key with an empty leading component:
/// Figment and the injected replay both drop such keys. This case therefore
/// constructs the key directly to exercise the categorized failure that the
/// helper must still report.
#[rstest]
#[case("")]
#[case(".broken")]
fn nest_entry_rejects_keys_that_cannot_form_an_object(#[case] key: &str) {
    let failure = CsvEnv::nest_entry(&Uncased::from(key), Value::from("value"))
        .expect_err("a key without a first component must not form a dictionary");

    assert!(
        matches!(failure.kind, CsvEnvFailure::InvalidNesting),
        "key {key:?} must carry the invalid-nesting cause, got {:?}",
        failure.kind
    );
    // The whole message is asserted so a regression that drops the key from
    // the caller-facing error fails here, not only a change to the wording.
    let error = failure.into_error();
    assert_eq!(
        error.to_string(),
        format!("environment key `{key}` produced a non-object value"),
        "the nested error must retain the offending key"
    );
    assert_eq!(
        error.count(),
        1,
        "the nesting failure is a single error, not a chain of causes"
    );
    assert!(
        !error.missing(),
        "the nesting failure must not be reported as a missing value"
    );
}

/// A populated dotted key still nests into a dictionary.
#[test]
fn nest_entry_builds_a_nested_dictionary() {
    let nested = CsvEnv::nest_entry(&Uncased::from("parent.child"), Value::from("value"))
        .expect("a populated dotted key must form a dictionary");

    assert_eq!(
        Value::Dict(Tag::Default, nested).find_ref("parent.child"),
        Some(&Value::from("value")),
        "the nested path must resolve to the parsed value"
    );
}
