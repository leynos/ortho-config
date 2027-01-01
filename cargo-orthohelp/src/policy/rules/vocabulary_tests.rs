//! Named cases for the off-policy vocabulary rules.
//!
//! Each row states a command surface and the exact findings the policy
//! specification requires: the rule identifier, the code, the command path
//! taken from the message, and the replacement. A rule that stops firing, fires
//! for an undeclared value, or recommends the wrong spelling fails the table
//! rather than agreeing with itself.
//!
//! The rows that expect no finding are as load-bearing as the others. They pin
//! the limits the design accepts: a root binary name is not a verb, a group is
//! not a leaf, a free-form or path-typed option declares no values to judge, an
//! unannotated custom type reaches agent context as nothing, and `text` has no
//! canonical replacement.

use googletest::prelude::*;
use pretty_assertions::assert_eq;
use rstest::rstest;

use super::vocabulary::check_vocabulary;
use crate::policy::rules::vocabulary_cases::{Situation, context, expected};
use crate::policy::{PolicyInputs, PolicyMode, PolicyReport, PolicySeverity};

/// Returns the command path a message names, or the empty string.
///
/// Every vocabulary message opens with the word `command` followed by the
/// path in backticks, so the first backtick-delimited field is that path.
fn path_of(message: &str) -> String {
    message.split('`').nth(1).unwrap_or_default().to_owned()
}

/// Reduces a report to the rows the table states.
fn rows(report: &PolicyReport) -> Vec<(String, String, String, Option<String>)> {
    report
        .results
        .iter()
        .map(|finding| {
            (
                finding.rule_id.clone(),
                finding.code.clone(),
                path_of(&finding.message),
                finding.replacement.clone(),
            )
        })
        .collect()
}

/// The table: every situation reports exactly its expected rows in `warn`.
#[rstest]
#[case(Situation::VerbInfo)]
#[case(Situation::VerbLs)]
#[case(Situation::FormatJson)]
#[case(Situation::FormatJsonTitle)]
#[case(Situation::FormatJsonUpper)]
#[case(Situation::OutputJson)]
#[case(Situation::SkipConfirmations)]
#[case(Situation::FormatText)]
#[case(Situation::OutputText)]
#[case(Situation::FormatPrefixed)]
#[case(Situation::ExceptionBareDash)]
#[case(Situation::ExceptionTripleDash)]
#[case(Situation::ExceptionOtherPath)]
#[case(Situation::ExceptionUnknownKind)]
#[case(Situation::RootLs)]
#[case(Situation::RootFormatJson)]
#[case(Situation::GroupInfo)]
#[case(Situation::GroupLs)]
#[case(Situation::FreeFormFormat)]
#[case(Situation::PathTypedOutput)]
#[case(Situation::PositionalFormat)]
#[case(Situation::UnannotatedCustomType)]
#[case(Situation::BooleanJson)]
#[case(Situation::VerbAndFlagOrder)]
fn each_situation_reports_exactly_its_expected_rows(#[case] situation: Situation) {
    let report = check_vocabulary(
        &context(situation),
        PolicyMode::Warn,
        &PolicyInputs::default(),
    );

    let want = expected(situation)
        .into_iter()
        .map(|(rule_id, code, path, replacement)| {
            (
                rule_id.to_owned(),
                code.to_owned(),
                path.to_owned(),
                replacement.map(str::to_owned),
            )
        })
        .collect::<Vec<_>>();

    assert_that!(rows(&report), eq(&want), "situation {situation:?}");
    for finding in &report.results {
        assert_eq!(
            finding.severity,
            PolicySeverity::Warn,
            "every enforcing finding is a warning; {situation:?} found {:?}",
            finding.severity
        );
        assert!(
            finding.location.is_none(),
            "agent context carries no source spans, so a finding has no location"
        );
    }
}

/// Contract C1: only the severity differs between `warn` and `deny`.
#[rstest]
fn warn_and_deny_differ_only_in_severity() {
    let context = context(Situation::VerbAndFlagOrder);
    let warn = check_vocabulary(&context, PolicyMode::Warn, &PolicyInputs::default());
    let deny = check_vocabulary(&context, PolicyMode::Deny, &PolicyInputs::default());

    assert_eq!(
        warn.results.len(),
        3,
        "the fixture must trip the verb and both flag spellings"
    );
    let content = |report: &PolicyReport| {
        report
            .results
            .iter()
            .map(|finding| (finding.code.clone(), finding.message.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        content(&warn),
        content(&deny),
        "warn and deny must report the same findings"
    );
    assert!(
        warn.results
            .iter()
            .all(|finding| finding.severity == PolicySeverity::Warn),
        "every warn-mode finding carries the warning severity"
    );
    assert!(
        deny.results
            .iter()
            .all(|finding| finding.severity == PolicySeverity::Deny),
        "every deny-mode finding carries the denial severity"
    );
    assert_eq!(warn.mode, PolicyMode::Warn, "the report echoes its mode");
    assert_eq!(deny.mode, PolicyMode::Deny, "the report echoes its mode");
}

/// Contract C1: `off` reports nothing but still advertises the vocabulary.
#[rstest]
fn off_mode_reports_no_findings() {
    let report = check_vocabulary(
        &context(Situation::VerbAndFlagOrder),
        PolicyMode::Off,
        &PolicyInputs::default(),
    );

    assert!(report.results.is_empty(), "off mode must report nothing");
    assert_eq!(report.summary.total, 0, "off mode's summary is empty");
    assert_eq!(
        report.vocabulary,
        crate::policy::Vocabulary::canonical(),
        "off mode still advertises the canonical vocabulary"
    );
}

/// Contract C1: the summary counts follow the severities.
#[rstest]
fn summaries_count_each_severity() {
    let context = context(Situation::VerbAndFlagOrder);
    let warn = check_vocabulary(&context, PolicyMode::Warn, &PolicyInputs::default());
    let deny = check_vocabulary(&context, PolicyMode::Deny, &PolicyInputs::default());

    assert_eq!(
        (warn.summary.warn, warn.summary.deny),
        (3, 0),
        "a warn-mode report counts warnings only"
    );
    assert_eq!(
        (deny.summary.warn, deny.summary.deny),
        (0, 3),
        "a deny-mode report counts denials only"
    );
    assert_eq!(deny.summary.total, 3, "the total is the result count");
}
/// A context that exercises one finding per rule and value class.
///
/// `widgets info` trips the verb rule, `widgets export` declares `--format
/// json` and `--skip-confirmations`, and `widgets find` stays silent. The
/// snapshot therefore shows both rules and both flag templates, and the later
/// silent command proves the report is not simply listing commands.
fn report_snapshot_context() -> ortho_config::AgentContext {
    use crate::policy::rules::vocabulary_cases::{cmd, option};

    let mut context = ortho_config::AgentContext::new("vocabulary-snapshot");
    context.commands.push(cmd(&["widgets", "info"], Vec::new()));
    context.commands.push(cmd(
        &["widgets", "export"],
        vec![
            option("format", &["json", "yaml"]),
            option("skip-confirmations", &[]),
        ],
    ));
    context.commands.push(cmd(&["widgets", "find"], Vec::new()));
    context
}

/// Each enforcing mode's whole report is locked as a snapshot.
///
/// Locking the document catches a reworded message, a changed identifier, a
/// replacement that drifts from the table, or a summary that drifts from the
/// results. `off` is not snapshotted: it is an empty report whose canonical
/// vocabulary is already pinned by [`off_mode_reports_no_findings`].
#[rstest]
#[case::warn(PolicyMode::Warn)]
#[case::deny(PolicyMode::Deny)]
fn vocabulary_report_snapshots_lock_each_mode(#[case] mode: PolicyMode) {
    let report = check_vocabulary(&report_snapshot_context(), mode, &PolicyInputs::default());
    let json = serde_json::to_string_pretty(&report).expect("serialize the vocabulary report");

    insta::assert_snapshot!(format!("vocabulary_report__{mode}"), json);
}
