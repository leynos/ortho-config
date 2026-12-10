//! Unit tests for the flag and placeholder formatters.
//!
//! These pin the exact roff each flag form renders, including the encoded
//! form of a hostile flag name.

use super::*;
use crate::schema::{CliMetadata, ValueType};
use rstest::{fixture, rstest};

use super::super::tests::starts_a_request_line;

#[rstest]
#[case(Some("verbose"), Some('v'), "\\fB\\-\\-verbose\\fR, \\fB\\-v\\fR")]
#[case(Some("help"), None, "\\fB\\-\\-help\\fR")]
#[case(None, Some('h'), "\\fB\\-h\\fR")]
#[case(None, None, "")]
fn format_flag_combinations(
    #[case] long: Option<&str>,
    #[case] short: Option<char>,
    #[case] expected: &str,
) {
    assert_eq!(
        format_flag(long, short),
        expected,
        "flag {long:?}/{short:?} should render as {expected:?}"
    );
}

#[rstest]
#[case(Some("x\n.tm injected"), None)]
#[case(Some("x\r.so /etc/passwd"), None)]
#[case(None, Some('"'))]
fn flag_names_cannot_start_a_request_line(#[case] long: Option<&str>, #[case] short: Option<char>) {
    let rendered = format_flag(long, short);
    assert!(
        !starts_a_request_line(&rendered),
        "flag name rendered a request line: {rendered:?}"
    );
    assert!(
        !rendered.contains(['\n', '\r']),
        "flag name should not span lines: {rendered:?}"
    );
}

#[rstest]
#[case(
    Some("port"),
    Some('p'),
    "\\fB\\-\\-port\\fR \\fINUM\\fR, \\fB\\-p\\fR \\fINUM\\fR"
)]
#[case(Some("port"), None, "\\fB\\-\\-port\\fR \\fINUM\\fR")]
#[case(None, Some('p'), "\\fB\\-p\\fR \\fINUM\\fR")]
#[case(None, None, "\\fINUM\\fR")]
fn required_value_placeholder_follows_the_flag(
    #[case] long: Option<&str>,
    #[case] short: Option<char>,
    #[case] expected: &str,
) {
    // The required form separates the flag from its placeholder with a space,
    // which is what distinguishes it from the optional form below. When neither
    // flag is present the separator has no flag to follow, so the bare
    // placeholder is returned alone.
    assert_eq!(
        format_flag_with_value(long, short, "NUM"),
        expected,
        "required value for {long:?}/{short:?} should render as {expected:?}"
    );
}

#[rstest]
fn flag_names_with_values_cannot_start_a_request_line() {
    let rendered = format_flag_with_value(Some("x\n.tm injected"), None, "NUM");
    assert!(
        !starts_a_request_line(&rendered),
        "flag name with a value rendered a request line: {rendered:?}"
    );
}

#[rstest]
#[case(
    Some("is-excited"),
    Some('i'),
    "\\fB\\-\\-is-excited\\fR\\fI[=BOOL]\\fR, \\fB\\-i\\fR\\fI[=BOOL]\\fR"
)]
#[case(Some("is-excited"), None, "\\fB\\-\\-is-excited\\fR\\fI[=BOOL]\\fR")]
#[case(None, Some('E'), "\\fB\\-E\\fR\\fI[=BOOL]\\fR")]
#[case(None, None, "\\fI[=BOOL]\\fR")]
fn optional_value_placeholder_joins_the_flag(
    #[case] long: Option<&str>,
    #[case] short: Option<char>,
    #[case] expected: &str,
) {
    // A space between the flag and the placeholder would document the
    // invalid `--flag =BOOL` spelling, which `require_equals` rejects.
    assert_eq!(
        format_flag_with_optional_value(long, short, "BOOL"),
        expected,
        "optional value for {long:?}/{short:?} should render as {expected:?}"
    );
}

#[rstest]
#[case(ValueType::String, "STRING")]
#[case(ValueType::Integer { bits: 32, signed: true }, "INT")]
#[case(ValueType::Float { bits: 64 }, "FLOAT")]
#[case(ValueType::Bool, "")]
#[case(ValueType::Duration, "DURATION")]
#[case(ValueType::Path, "PATH")]
#[case(ValueType::IpAddr, "IP")]
#[case(ValueType::Hostname, "HOST")]
#[case(ValueType::Url, "URL")]
#[case(ValueType::Enum { variants: vec![] }, "CHOICE")]
#[case(ValueType::List { of: Box::new(ValueType::String) }, "LIST")]
#[case(ValueType::Map { of: Box::new(ValueType::String) }, "MAP")]
#[case(ValueType::Custom { name: "MyType".to_owned() }, "MYTYPE")]
fn value_type_placeholder_mapping(#[case] vt: ValueType, #[case] expected: &str) {
    assert_eq!(
        value_type_placeholder(&vt).as_ref(),
        expected,
        "value type {vt:?} should map to {expected:?}"
    );
}

/// The boolean option every placeholder-precedence case shares.
#[fixture]
fn excited_flag() -> CliMetadata {
    CliMetadata {
        long: Some("excited".to_owned()),
        short: None,
        value_name: None,
        multiple: false,
        takes_value: true,
        value_optional: true,
        possible_values: vec!["true".to_owned(), "false".to_owned()],
        hide_in_help: false,
        positional: None,
    }
}

/// Renders `format_option` for the shared flag with the case's value name.
fn render_optional(
    mut flag: CliMetadata,
    value_name: Option<&str>,
    placeholder: &str,
    fallback: &str,
) -> String {
    flag.value_name = value_name.map(str::to_owned);
    format_option(&flag, Some(placeholder), fallback)
}

#[rstest]
#[case::absent(None, "VALUE")]
#[case::empty(Some(""), "VALUE")]
#[case::controls_only(Some("\u{0}\u{0b}"), "VALUE")]
#[case::explicit_name(Some("BOOL"), "BOOL")]
fn placeholder_precedence(
    excited_flag: CliMetadata,
    #[case] value_name: Option<&str>,
    #[case] expected: &str,
) {
    // The roff call sites derive the placeholder from `ValueType::Bool`,
    // which yields `""`; a candidate that encodes to nothing therefore has to
    // fall through to the same final fallback as an absent one.
    let placeholder = value_type_placeholder(&ValueType::Bool);
    assert_eq!(
        placeholder.as_ref(),
        "",
        "a boolean has no natural placeholder"
    );
    assert_eq!(
        render_optional(excited_flag, value_name, &placeholder, "VALUE"),
        format!("\\fB\\-\\-excited\\fR\\fI[={expected}]\\fR"),
        "value name {value_name:?} should render the {expected} placeholder"
    );
}

#[test]
fn explicit_name_wins_over_distinct_usable_candidates() {
    // All three candidates are usable and distinct, so this proves the
    // ordering rather than the fallback.
    let flag = excited_flag();
    assert_eq!(
        render_optional(flag, Some("BOOL"), "PLACEHOLDER", "VALUE"),
        "\\fB\\-\\-excited\\fR\\fI[=BOOL]\\fR",
        "an explicit usable name should beat both other candidates"
    );
}

#[test]
fn unusable_explicit_name_falls_through_to_the_type_placeholder() {
    // The type placeholder is consulted before the final fallback, so a usable
    // one wins even when the explicit name encodes to nothing.
    let flag = excited_flag();
    assert_eq!(
        render_optional(flag, Some("\u{0}"), "PLACEHOLDER", "VALUE"),
        "\\fB\\-\\-excited\\fR\\fI[=PLACEHOLDER]\\fR",
        "an unusable explicit name should fall through to the type placeholder"
    );
}
