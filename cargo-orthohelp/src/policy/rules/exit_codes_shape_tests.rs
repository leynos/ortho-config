//! Invalid-shape, sibling, and ordering cases for the exit-code coverage rule.
//!
//! These pin the error taxonomy's structural rejections, the independence of
//! equal-path sibling declarations, and the stable path ordering of findings.

use ortho_config::AgentContext;
use ortho_config::agent_context::OutputContract;
use rstest::rstest;

use super::exit_codes::check_exit_codes;
use super::exit_codes_tests::{assert_findings, command_with_output, report_for, taxonomy};
use crate::policy::PolicyMode;

/// Builds a taxonomy for each invalid-shape case.
fn invalid_shape(case: &str) -> (OutputContract, &'static str) {
    match case {
        "invalid_name" => (
            taxonomy(&[("Bad Name", "x")], &[]),
            "does not match `[a-z][a-z0-9_]*`",
        ),
        "blank_meaning" => (taxonomy(&[("ok", "   ")], &[(0, "ok")]), "blank meaning"),
        "duplicate_name" => (
            taxonomy(&[("ok", "a"), ("ok", "b")], &[(0, "ok")]),
            "declared more than once",
        ),
        "dangling" => (
            taxonomy(&[("ok", "a")], &[(0, "ok"), (2, "nope")]),
            "code 2 targets an undeclared class",
        ),
        _ => (
            taxonomy(&[("ok", "a")], &[(0, "ok"), (2, "ok")]),
            "both success code 0 and a failure code",
        ),
    }
}

/// Malformed class lists, dangling targets, and mixed roles each yield one
/// invalid finding and suppress coverage findings.
#[rstest]
#[case::invalid_name("invalid_name")]
#[case::blank_meaning("blank_meaning")]
#[case::duplicate_name("duplicate_name")]
#[case::dangling("dangling")]
#[case::mixed("mixed")]
fn invalid_shape_yields_exactly_one_invalid_finding(#[case] case: &str) {
    let (output, fragment) = invalid_shape(case);
    let report = report_for(Some(output), PolicyMode::Deny);
    assert_findings(
        &report,
        PolicyMode::Deny,
        &[("exit_code_invalid", fragment)],
    );
}

/// An invalid class name and a dangling target never echo untrusted text.
#[test]
fn invalid_shape_never_echoes_untrusted_text() {
    let output = taxonomy(&[("BAD\nNAME", "meaning")], &[(5, "SECRET_TOKEN_VALUE")]);
    let report = report_for(Some(output), PolicyMode::Deny);
    assert_eq!(report.results.len(), 1, "one invalid finding is expected");
    let message = report
        .results
        .first()
        .map_or("", |finding| finding.message.as_str());
    for leaked in ["SECRET_TOKEN_VALUE", "BAD\nNAME"] {
        assert!(
            !message.contains(leaked),
            "untrusted text {leaked:?} must not appear in the finding: {message}"
        );
    }
}

/// A taxonomy invalid for several reasons collects all defects in one finding
/// in a deterministic order.
#[test]
fn invalid_finding_collects_multiple_defects_deterministically() {
    let output = taxonomy(
        &[("dup", "a"), ("dup", "b")],
        &[(0, "dup"), (1, "dup"), (2, "ghost")],
    );
    let report = report_for(Some(output), PolicyMode::Deny);
    assert_eq!(
        report.results.len(),
        1,
        "exactly one invalid finding is expected"
    );
    let message = report
        .results
        .first()
        .map_or("", |finding| finding.message.as_str());
    let duplicate = message.find("declared more than once");
    let dangling = message.find("code 2 targets an undeclared class");
    let mixed = message.find("both success code 0 and a failure code");
    assert!(
        matches!((duplicate, dangling, mixed), (Some(a), Some(b), Some(c)) if a < b && b < c),
        "defects must appear in class-list, dangling, mixed order: {message}"
    );
}

/// A sibling declaring the same names with a different mapping does not cover
/// its neighbour's classes.
#[test]
fn same_name_sibling_does_not_cover_the_command() {
    let mut context = AgentContext::new("exit-code-siblings");
    context.commands.push(command_with_output(
        &["shared"],
        Some(taxonomy(&[("alone", "x")], &[(0, "alone")])),
    ));
    context.commands.push(command_with_output(
        &["shared"],
        Some(taxonomy(&[("alone", "x")], &[])),
    ));

    let report = check_exit_codes(&context, PolicyMode::Deny);
    assert_findings(
        &report,
        PolicyMode::Deny,
        &[("exit_code_missing", "`alone`")],
    );
}

/// Equal counts alone do not establish coverage: an alias can leave a class
/// uncovered while the number of codes equals the number of classes.
#[test]
fn count_only_or_global_lookup_implementations_fail() {
    let output = taxonomy(
        &[("first", "a"), ("second", "b")],
        &[(2, "first"), (5, "first")],
    );
    let report = report_for(Some(output), PolicyMode::Deny);
    assert_findings(
        &report,
        PolicyMode::Deny,
        &[("exit_code_missing", "`second`")],
    );
}

/// Findings follow command-path order, with equal paths keeping encounter
/// order and never being deduplicated.
#[test]
fn findings_follow_command_path_order_with_stable_ties() {
    let mut context = AgentContext::new("exit-code-order");
    context.commands.push(command_with_output(
        &["zebra"],
        Some(taxonomy(&[("late", "x")], &[])),
    ));
    context.commands.push(command_with_output(
        &["alpha"],
        Some(taxonomy(&[("first", "x")], &[])),
    ));
    context.commands.push(command_with_output(
        &["alpha"],
        Some(taxonomy(&[("second", "x")], &[])),
    ));

    let report = check_exit_codes(&context, PolicyMode::Warn);
    let names = report
        .results
        .iter()
        .map(|finding| {
            if finding.message.contains("`first`") {
                "first"
            } else if finding.message.contains("`second`") {
                "second"
            } else if finding.message.contains("`late`") {
                "late"
            } else {
                "unexpected"
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        ["first", "second", "late"],
        "findings must be ordered by command path and keep encounter order on ties"
    );
}
