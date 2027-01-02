//! Sentinel tests proving static findings never echo the command path or an
//! undeclared code target.
//!
//! ADR-0041 permits static coverage findings to name the declared class they
//! report, but the `ExecPlan` forbids sensitive paths in any message. A
//! hand-built [`AgentCommand`](ortho_config::AgentCommand) can carry arbitrary
//! text in `path` and in an undeclared code target, so these tests place
//! sentinels there and assert that the serialized report never contains them,
//! while each occurrence is still identified by its one-based position in
//! command-path order.
//!
//! This module lives beside the static rule, not the observed rule, because
//! the two deliberately apply different message contracts.

use ortho_config::agent_context::OutputContract;
use ortho_config::{AgentCommand, AgentContext};
use rstest::rstest;

use super::super::exit_codes_tests::{assert_findings, command_with_output, report_for, taxonomy};
use super::check_exit_codes;
use crate::policy::{PolicyMode, PolicyReport};

/// Sentinel standing in for a sensitive command path.
const PATH_SENTINEL: &str = "SECRET_PATH_9f3a7c";

/// Sentinel standing in for a sensitive parent directory segment.
const DIR_SENTINEL: &str = "SECRET_DIR_8c2e";

/// Builds a command whose path carries both path sentinels.
fn sentinel_command(output: Option<OutputContract>) -> AgentCommand {
    command_with_output(&[DIR_SENTINEL, PATH_SENTINEL], output)
}

/// Serializes the report and returns it as a string.
fn serialized(report: &PolicyReport) -> String {
    serde_json::to_string(report).expect("the report should serialize")
}

/// A missing-code finding never reaches a serialized finding through the path.
#[test]
fn missing_code_finding_never_echoes_the_command_path() {
    let output = taxonomy(&[("success", "ok"), ("usage", "bad")], &[(0, "success")]);
    let mut context = AgentContext::new("path-sentinel-missing");
    context.commands.push(sentinel_command(Some(output)));
    let report = check_exit_codes(&context, PolicyMode::Deny);
    let text = serialized(&report);
    for sentinel in [PATH_SENTINEL, DIR_SENTINEL] {
        assert!(
            !text.contains(sentinel),
            "the path sentinel {sentinel:?} must not reach findings: {text}"
        );
    }
    let finding = report
        .results
        .first()
        .expect("an uncovered class should produce one finding");
    assert_eq!(
        finding.code, "exit_code_missing",
        "the uncovered class should be reported as `exit_code_missing`: {text}"
    );
    assert!(
        finding
            .message
            .starts_with("the command at position 1 in command-path order"),
        "the finding should identify the command by its one-based position: {}",
        finding.message
    );
}

/// An invalid-taxonomy finding never echoes the command path.
#[test]
fn invalid_taxonomy_finding_never_echoes_the_command_path() {
    let output = taxonomy(&[("Bad Name", "x")], &[]);
    let mut context = AgentContext::new("path-sentinel-invalid");
    context.commands.push(sentinel_command(Some(output)));
    let report = check_exit_codes(&context, PolicyMode::Deny);
    let text = serialized(&report);
    for sentinel in [PATH_SENTINEL, DIR_SENTINEL] {
        assert!(
            !text.contains(sentinel),
            "the path sentinel {sentinel:?} must not reach findings: {text}"
        );
    }
    assert_eq!(
        report.results.first().map(|finding| finding.code.as_str()),
        Some("exit_code_invalid"),
        "the malformed taxonomy should be reported as `exit_code_invalid`: {text}"
    );
}

/// Equal-path siblings keep distinct ordinals and never echo the shared path.
#[test]
fn equal_path_siblings_are_identified_by_distinct_ordinals() {
    let missing = taxonomy(&[("success", "ok")], &[]);
    let other = taxonomy(&[("usage", "bad")], &[]);
    let mut context = AgentContext::new("path-sentinel-siblings");
    context.commands.push(sentinel_command(Some(missing)));
    context.commands.push(sentinel_command(Some(other)));
    let report = check_exit_codes(&context, PolicyMode::Deny);
    let text = serialized(&report);
    assert!(
        !text.contains(PATH_SENTINEL) && !text.contains(DIR_SENTINEL),
        "neither sentinel may reach findings: {text}"
    );
    let ordinals = report
        .results
        .iter()
        .map(|finding| {
            if finding
                .message
                .starts_with("the command at position 1 in command-path order")
            {
                Some(1)
            } else if finding
                .message
                .starts_with("the command at position 2 in command-path order")
            {
                Some(2)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        ordinals,
        [Some(1), Some(2)],
        "each sibling occurrence keeps its own ordinal: {text}"
    );
}

/// Ordinals follow command-path order, not declaration order.
///
/// `alpha` sorts before `zebra`, so the class declared on `alpha` is reported
/// at position 1 and the class declared on `zebra` at position 2, whichever
/// order the two commands were declared in.
#[rstest]
#[case::declared_in_order("alpha", "zebra")]
#[case::declared_out_of_order("zebra", "alpha")]
fn ordinal_follows_command_path_order(#[case] first: &str, #[case] second: &str) {
    let mut context = AgentContext::new("path-sentinel-order");
    context.commands.push(command_with_output(
        &[first],
        Some(single_class_taxonomy(first)),
    ));
    context.commands.push(command_with_output(
        &[second],
        Some(single_class_taxonomy(second)),
    ));
    let report = check_exit_codes(&context, PolicyMode::Deny);
    let alpha = report
        .results
        .iter()
        .find(|finding| finding.message.contains("`alpha_class`"))
        .expect("the alpha command should produce a finding");
    let zebra = report
        .results
        .iter()
        .find(|finding| finding.message.contains("`zebra_class`"))
        .expect("the zebra command should produce a finding");
    assert!(
        alpha
            .message
            .starts_with("the command at position 1 in command-path order"),
        "alpha should be position 1 in path order: {}",
        alpha.message
    );
    assert!(
        zebra
            .message
            .starts_with("the command at position 2 in command-path order"),
        "zebra should be position 2 in path order: {}",
        zebra.message
    );
}

/// Builds a taxonomy with one uncovered class named `{name}_class`.
fn single_class_taxonomy(name: &str) -> OutputContract {
    let class_name = format!("{name}_class");
    taxonomy(&[(class_name.as_str(), "meaning")], &[])
}

/// A dangling target that matches the class-name grammar and an undeclared
/// class shared by code `0` and a positive code are still never named.
#[rstest]
#[case::dangling_grammar_valid(
    taxonomy(&[("success", "ok")], &[(0, "success"), (5, "sk_live_secret_4b8e2d")]),
    "code 5 targets an undeclared class",
    "sk_live_secret_4b8e2d"
)]
#[case::mixed_role_undeclared(
    taxonomy(&[("success", "ok")], &[(0, "sk_live_secret_4b8e2d"), (5, "sk_live_secret_4b8e2d")]),
    "a class is mapped by both success code 0 and a failure code",
    "sk_live_secret_4b8e2d"
)]
fn undeclared_target_is_never_echoed(
    #[case] output: OutputContract,
    #[case] expected: &str,
    #[case] sentinel: &str,
) {
    let report = report_for(Some(output), PolicyMode::Deny);
    let text = serde_json::to_string(&report).expect("the report should serialize");
    assert!(
        !text.contains(sentinel),
        "the undeclared target {sentinel:?} must not reach the serialized report: {text}"
    );
    assert_findings(
        &report,
        PolicyMode::Deny,
        &[("exit_code_invalid", expected)],
    );
}
