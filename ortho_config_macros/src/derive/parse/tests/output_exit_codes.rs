//! Tests for `#[ortho_config(output(exit_code(...)))]` parsing and validation.
//!
//! Numeric mappings are checked separately from the class grammar they
//! reference. The derive rejects malformed literals, duplicate numbers, unknown
//! targets, and a class shared by success and failure; incomplete coverage is
//! deliberately left to the policy lint. Forward references across separate
//! `output(...)` groups are legal, so relationship checks run after collection.

use super::super::doc_types::ExitCodeAttr;
use super::output_attrs::{Declaration, Needle, assert_rejected, parse_output};
use anyhow::{Result, ensure};
use rstest::rstest;

/// Renders one code mapping for assertion messages.
fn code_mapping(entry: &ExitCodeAttr) -> String {
    format!("{} -> {}", entry.code, entry.class)
}

/// A complete block with classes, codes, and forward references parses.
#[test]
fn parses_exit_code_mappings_in_declaration_order() -> Result<()> {
    let output = parse_output(Declaration(
        r#"output(
            exit_code(code = 5, class = "external_tool_failure"),
            exit_code(code = 0, class = "success"),
            exit_code(code = 2, class = "usage"),
            exit_code(code = 10, class = "partial"),
            exit_code(code = 255, class = "fatal"),
            exit_class(name = "success", meaning = "The command completed"),
            exit_class(name = "usage", meaning = "The invocation was invalid"),
            exit_class(name = "external_tool_failure", meaning = "An external tool failed"),
            exit_class(name = "partial", meaning = "Some work succeeded"),
            exit_class(name = "fatal", meaning = "The command could not continue")
        )"#,
    ))?;

    let mappings = output
        .exit_codes
        .iter()
        .map(code_mapping)
        .collect::<Vec<_>>();
    ensure!(
        mappings
            == [
                "5 -> external_tool_failure",
                "0 -> success",
                "2 -> usage",
                "10 -> partial",
                "255 -> fatal",
            ],
        "codes should keep declaration order, got: {mappings:?}"
    );
    Ok(())
}

/// A code may name a class declared in a later `output(...)` group.
#[test]
fn exit_code_may_forward_reference_a_later_group() -> Result<()> {
    let output = parse_output(Declaration(
        r#"output(exit_code(code = 2, class = "usage")),
           output(exit_class(name = "usage", meaning = "The invocation was invalid"))"#,
    ))?;

    let mappings = output
        .exit_codes
        .iter()
        .map(code_mapping)
        .collect::<Vec<_>>();
    ensure!(
        mappings == ["2 -> usage"],
        "a forward reference across groups must resolve, got: {mappings:?}"
    );
    Ok(())
}

/// Distinct codes may share a class, so a class can act as an alias.
#[test]
fn distinct_codes_may_alias_one_class() -> Result<()> {
    let output = parse_output(Declaration(
        r#"output(
            exit_code(code = 1, class = "failure"),
            exit_code(code = 3, class = "failure"),
            exit_class(name = "failure", meaning = "The command failed")
        )"#,
    ))?;

    ensure!(
        output.exit_codes.len() == 2,
        "aliases are allowed, got {} entries",
        output.exit_codes.len()
    );
    Ok(())
}

/// A code mapped to a class not declared by any group is rejected.
#[test]
fn rejects_undeclared_exit_code_target() {
    assert_rejected(
        Declaration(
            r#"output(
                exit_code(code = 2, class = "usage"),
                exit_class(name = "success", meaning = "The command completed")
            )"#,
        ),
        Needle("exit code 2 maps to undeclared exit class 'usage'"),
    );
}

/// A code repeated within one group is rejected.
#[test]
fn rejects_duplicate_code_within_one_group() {
    assert_rejected(
        Declaration(
            r#"output(
                exit_code(code = 2, class = "usage"),
                exit_code(code = 2, class = "success"),
                exit_class(name = "usage", meaning = "The invocation was invalid"),
                exit_class(name = "success", meaning = "The command completed")
            )"#,
        ),
        Needle("duplicate exit code 2"),
    );
}

/// A code repeated across groups is rejected after collection.
#[test]
fn rejects_duplicate_code_across_groups() {
    assert_rejected(
        Declaration(
            r#"output(exit_code(code = 2, class = "usage")),
               output(exit_code(code = 2, class = "usage")),
               output(exit_class(name = "usage", meaning = "The invocation was invalid"))"#,
        ),
        Needle("duplicate exit code 2"),
    );
}

/// A class shared by code zero and a positive code is rejected.
#[test]
fn rejects_class_shared_between_success_and_failure() {
    assert_rejected(
        Declaration(
            r#"output(
                exit_code(code = 0, class = "done"),
                exit_code(code = 1, class = "done"),
                exit_class(name = "done", meaning = "The command finished")
            )"#,
        ),
        Needle("mapped to both code 0 and code 1"),
    );
}

/// Existing relationships between classes stay valid: zero disjoint from positive.
#[test]
fn allows_separate_success_and_failure_classes() -> Result<()> {
    let output = parse_output(Declaration(
        r#"output(
            exit_code(code = 0, class = "success"),
            exit_code(code = 2, class = "usage"),
            exit_class(name = "success", meaning = "The command completed"),
            exit_class(name = "usage", meaning = "The invocation was invalid")
        )"#,
    ))?;

    ensure!(
        output.exit_codes.len() == 2,
        "distinct roles are allowed, got {} entries",
        output.exit_codes.len()
    );
    Ok(())
}

/// Rejected exit-code declarations, each paired with the diagnostic it must produce.
#[rstest]
#[case::negative_code(
    r#"output(exit_code(code = -1, class = "success"))"#,
    "exit code `code` must be an unsuffixed decimal integer"
)]
#[case::code_above_byte(
    r#"output(exit_code(code = 256, class = "success"))"#,
    "invalid exit code `256`"
)]
#[case::code_as_string(
    r#"output(exit_code(code = "5", class = "success"))"#,
    "exit code `code` must be an unsuffixed decimal integer"
)]
#[case::code_with_suffix(
    r#"output(exit_code(code = 5u8, class = "success"))"#,
    "invalid exit code `5u8`"
)]
#[case::code_in_hex(
    r#"output(exit_code(code = 0x5, class = "success"))"#,
    "invalid exit code `0x5`"
)]
#[case::code_with_separator(
    r#"output(exit_code(code = 2_5, class = "success"))"#,
    "invalid exit code `2_5`"
)]
#[case::code_with_leading_zero(
    r#"output(exit_code(code = 05, class = "success"))"#,
    "invalid exit code `05`"
)]
#[case::code_without_class(r"output(exit_code(code = 5))", "requires `class")]
#[case::class_without_code(r#"output(exit_code(class = "success"))"#, "requires `code")]
#[case::class_name_invalid(
    r#"output(exit_code(code = 5, class = "External"))"#,
    "invalid exit class name 'External'"
)]
#[case::non_string_class_target(
    r"output(exit_code(code = 5, class = 5))",
    "exit code `class` must be a string literal"
)]
#[case::repeated_code_member(
    r#"output(exit_code(code = 5, code = 6, class = "success"))"#,
    "duplicate exit code member `code`"
)]
#[case::repeated_class_member_in_code_entry(
    r#"output(exit_code(code = 5, class = "a", class = "b"))"#,
    "duplicate exit code member `class`"
)]
#[case::unknown_code_member(
    r#"output(exit_code(code = 5, class = "success", severity = "high"))"#,
    "unknown exit code member `severity`"
)]
fn rejects_invalid_exit_code_declarations(#[case] declaration: &str, #[case] needle: &str) {
    assert_rejected(Declaration(declaration), Needle(needle));
}
