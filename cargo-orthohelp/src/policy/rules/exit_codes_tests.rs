//! Truth table and negative controls for the exit-code coverage rule.
//!
//! The expectations restate the specification from ADR-0041 and
//! `docs/agent-native-cli-design.md` §6.2.2 rather than calling the production
//! predicates: every taxonomy shape is named together with the findings the
//! rule must emit in each enforcement mode.

use ortho_config::agent_context::{ExitClass, ExitCode, OutputContract};
use ortho_config::{AgentCommand, InteractionMode, MutationEffect};
use rstest::rstest;

use super::exit_codes::check_exit_codes;
use super::tests::{command, ctx_for_command};
use crate::policy::{PolicyMode, PolicyReport, PolicySeverity, Vocabulary};

/// Builds an output block with exactly the supplied classes and codes.
pub(super) fn taxonomy(classes: &[(&str, &str)], codes: &[(u8, &str)]) -> OutputContract {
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

/// Attaches an optional output block to an otherwise inert command.
pub(super) fn command_with_output(path: &[&str], output: Option<OutputContract>) -> AgentCommand {
    let mut cmd = command(
        path,
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    cmd.output = output;
    cmd
}

/// Checks one command in one enforcement mode.
pub(super) fn report_for(output: Option<OutputContract>, mode: PolicyMode) -> PolicyReport {
    check_exit_codes(
        &ctx_for_command(command_with_output(&["probe"], output)),
        mode,
    )
}

/// Projects the severity a mode gives every finding.
fn expected_severity(mode: PolicyMode) -> PolicySeverity {
    match mode {
        PolicyMode::Warn => PolicySeverity::Warn,
        _ => PolicySeverity::Deny,
    }
}

/// Asserts that a report holds exactly the expected `(code, message fragment)`
/// pairs in order, with the mode's severity and a matching summary.
pub(super) fn assert_findings(report: &PolicyReport, mode: PolicyMode, expected: &[(&str, &str)]) {
    assert_eq!(
        report.results.len(),
        expected.len(),
        "expected {} findings in {mode} mode, got {:#?}",
        expected.len(),
        report.results
    );
    for (finding, (code, fragment)) in report.results.iter().zip(expected.iter().copied()) {
        assert_eq!(
            finding.rule_id, "agent-native.output.exit-codes",
            "the stable rule identifier is part of the contract"
        );
        assert_eq!(&finding.code, code, "unexpected finding code");
        assert_eq!(
            finding.severity,
            expected_severity(mode),
            "the finding severity must follow the enforcement mode"
        );
        assert!(
            finding.location.is_none(),
            "agent context carries no source spans, so location stays absent"
        );
        assert!(
            finding.message.contains(fragment),
            "the explanation must contain {fragment:?}: {}",
            finding.message
        );
    }
    let count = expected.len();
    assert_eq!(report.summary.total, count, "the summary total must match");
    let (warn, deny) = match mode {
        PolicyMode::Warn => (count, 0),
        _ => (0, count),
    };
    assert_eq!(report.summary.warn, warn, "the warning count must match");
    assert_eq!(report.summary.deny, deny, "the deny count must match");
}

/// Asserts that a report is empty and still self-describing.
pub(super) fn assert_no_findings(report: &PolicyReport, mode: PolicyMode) {
    assert!(
        report.results.is_empty(),
        "expected no findings in {mode} mode, got {:#?}",
        report.results
    );
    assert_eq!(report.mode, mode, "the report must echo the mode");
    assert_eq!(
        report.vocabulary,
        Vocabulary::canonical(),
        "every report advertises the canonical vocabulary"
    );
    assert_eq!(report.summary.total, 0, "the summary total must be zero");
}

/// A fully covered taxonomy is clean, a partial one reports each uncovered
/// class in declaration order, and off mode is silent in every case.
#[rstest]
fn coverage_verdict_follows_the_specification(
    #[values(PolicyMode::Off, PolicyMode::Warn, PolicyMode::Deny)] mode: PolicyMode,
    #[values(true, false)] complete: bool,
) {
    let classes = [("success", "ok"), ("usage", "bad"), ("tool", "failed")];
    let codes: &[(u8, &str)] = if complete {
        &[(0, "success"), (2, "usage"), (5, "tool")]
    } else {
        &[(0, "success"), (5, "tool")]
    };
    let report = report_for(Some(taxonomy(&classes, codes)), mode);
    assert_eq!(report.mode, mode, "the report must echo the mode");
    assert_eq!(
        report.vocabulary,
        Vocabulary::canonical(),
        "every report advertises the canonical vocabulary"
    );
    if mode == PolicyMode::Off || complete {
        assert_no_findings(&report, mode);
    } else {
        assert_findings(&report, mode, &[("exit_code_missing", "`usage`")]);
    }
}

/// Aliases cover one class with several positive codes, and another class
/// keeps its own single code.
#[test]
fn aliases_cover_the_class_without_duplicating_findings() {
    let output = taxonomy(
        &[("success", "ok"), ("io_failure", "an I/O operation failed")],
        &[
            (0, "success"),
            (4, "io_failure"),
            (5, "io_failure"),
            (10, "io_failure"),
            (255, "io_failure"),
        ],
    );
    let report = report_for(Some(output), PolicyMode::Deny);
    assert_no_findings(&report, PolicyMode::Deny);
}

/// Removing one alias uncovers the class only when it was the last mapping.
#[test]
fn removing_one_alias_only_uncovers_the_target_when_it_was_the_last() {
    let classes = [("io_failure", "an I/O operation failed")];
    let two_aliases = taxonomy(&classes, &[(4, "io_failure"), (5, "io_failure")]);
    assert_no_findings(
        &report_for(Some(two_aliases), PolicyMode::Deny),
        PolicyMode::Deny,
    );
    let one_alias_left = taxonomy(&classes, &[(5, "io_failure")]);
    assert_no_findings(
        &report_for(Some(one_alias_left), PolicyMode::Deny),
        PolicyMode::Deny,
    );
    let last_alias_removed = taxonomy(&classes, &[]);
    assert_findings(
        &report_for(Some(last_alias_removed), PolicyMode::Deny),
        PolicyMode::Deny,
        &[("exit_code_missing", "`io_failure`")],
    );
}

/// A zero-only mapping reports every unmapped class; success mapped to zero
/// is itself covered.
#[test]
fn zero_only_mapping_reports_every_other_class_in_order() {
    let output = taxonomy(
        &[("success", "ok"), ("usage", "bad"), ("tool", "failed")],
        &[(0, "success")],
    );
    let report = report_for(Some(output), PolicyMode::Deny);
    assert_findings(
        &report,
        PolicyMode::Deny,
        &[
            ("exit_code_missing", "`usage`"),
            ("exit_code_missing", "`tool`"),
        ],
    );
}

/// A class list with no code at all reports every declared class.
#[test]
fn classes_without_any_code_report_every_class() {
    let output = taxonomy(&[("success", "ok"), ("usage", "bad")], &[]);
    let report = report_for(Some(output), PolicyMode::Warn);
    assert_findings(
        &report,
        PolicyMode::Warn,
        &[
            ("exit_code_missing", "`success`"),
            ("exit_code_missing", "`usage`"),
        ],
    );
}

/// An absent block and an empty block make no claim.
#[rstest]
#[case::absent(None)]
#[case::empty(Some(taxonomy(&[], &[])))]
fn absent_or_empty_taxonomy_produces_no_finding(#[case] output: Option<OutputContract>) {
    let report = report_for(output, PolicyMode::Deny);
    assert_no_findings(&report, PolicyMode::Deny);
}

/// A contradictory taxonomy reports the offending class as invalid.
///
/// A code targeting an undeclared class is dangling and described without
/// naming the target, while a class mapped by both zero and a positive code is
/// named only when it is declared.
#[rstest]
#[case::dangling_target(
    taxonomy(&[("success", "ok")], &[(0, "success"), (5, "ghost")]),
    "targets an undeclared class"
)]
#[case::mixed_role(
    taxonomy(
        &[("success", "ok"), ("usage", "bad")],
        &[(0, "usage"), (2, "usage")]
    ),
    "`usage`"
)]
fn contradictory_taxonomy_is_invalid(#[case] output: OutputContract, #[case] offending: &str) {
    let report = report_for(Some(output), PolicyMode::Deny);
    assert_findings(
        &report,
        PolicyMode::Deny,
        &[("exit_code_invalid", offending)],
    );
}
