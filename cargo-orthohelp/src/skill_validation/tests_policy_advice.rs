//! Tests for the shared off-policy table's advice.
//!
//! Three corrections to the table change what the skill validator advises:
//! `--skip-confirmations` maps to `--force`, `json` values compare ignoring
//! ASCII case, and `--format text` earns nothing. Each case here pins one of
//! them through `validate`, so the table and its consumer cannot drift.

use pretty_assertions::assert_eq;
use rstest::rstest;

use super::report::codes;
use super::support::{
    codes_of, command, example, input, manifest, only, option_use, policy, reference, surface,
};
use super::validate;
use crate::policy::PolicyMode;

#[test]
fn skip_confirmations_is_advised_towards_force() {
    // Design §6.1 names `--force` as the destructive bypass. `--no-input` means
    // "never prompt, and fail if input is needed", so following the old advice
    // would make a previously auto-confirming script start failing.
    let commands = surface(vec![command(&["tool", "export"], &["skip-confirmations"])]);
    // The manifest declaration alone is enough: `--skip-confirmations` is not
    // value-sensitive, so the declaration shape carries all the evidence the
    // rule needs. An example use as well would report the same spelling twice,
    // once per claim source.
    let claims = input(
        vec![manifest(
            "operation-skill",
            vec![reference(&["tool", "export"], &["skip-confirmations"])],
        )],
        Vec::new(),
    );

    let report = validate(&claims, &commands, &policy(PolicyMode::Deny))
        .expect("the surface is unambiguous");

    let finding = only(&report);
    assert_eq!(finding.code, codes::POLICY_NONCANONICAL_FLAG);
    assert!(
        finding.message.contains("--force"),
        "the advice must name --force: {}",
        finding.message
    );
    assert!(
        !finding.message.contains("--no-input"),
        "the advice must not name --no-input: {}",
        finding.message
    );
}

#[rstest]
#[case("Json")]
#[case("JSON")]
fn a_capitalized_json_value_is_still_advised_against(#[case] value: &str) {
    // The override records the author's spelling verbatim, so `enum(Json)` and
    // `enum(json)` describe the same values; the table compares ignoring ASCII
    // case so both consumers give the same advice.
    let commands = surface(vec![command(&["tool", "export"], &["format"])]);
    let claims = input(
        vec![manifest(
            "operation-skill",
            vec![reference(&["tool", "export"], &["format"])],
        )],
        vec![example(
            "operation-skill",
            1,
            &["tool", "export"],
            vec![option_use("format", Some(value), 1)],
        )],
    );

    let report = validate(&claims, &commands, &policy(PolicyMode::Deny))
        .expect("the surface is unambiguous");

    let finding = only(&report);
    assert_eq!(finding.code, codes::POLICY_NONCANONICAL_FLAG);
    assert!(
        finding.message.contains("--json"),
        "a `{value}` value must be advised towards --json: {}",
        finding.message
    );
}

#[test]
fn a_text_format_value_earns_no_advice() {
    // `--plain` is a plain-text fallback for when human formatting breaks
    // machine use, not the canonical form of `--format text`. Recommending it
    // would mislead, so the table has no replacement for `text`.
    let commands = surface(vec![command(&["tool", "export"], &["format"])]);
    let claims = input(
        vec![manifest(
            "operation-skill",
            vec![reference(&["tool", "export"], &["format"])],
        )],
        vec![example(
            "operation-skill",
            1,
            &["tool", "export"],
            vec![option_use("format", Some("text"), 1)],
        )],
    );

    let report = validate(&claims, &commands, &policy(PolicyMode::Deny))
        .expect("the surface is unambiguous");

    assert!(
        report.findings.is_empty(),
        "`--format text` must earn no advice: {:?}",
        codes_of(&report)
    );
}
