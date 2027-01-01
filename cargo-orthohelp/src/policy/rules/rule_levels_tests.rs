//! Named per-rule level cases beyond the finite witness matrix.
//!
//! These pin ordering, field preservation, scoped suppression, sibling and
//! repeated-finding contracts that the matrix exercises one row at a time.

use pretty_assertions::assert_eq;

use ortho_config::agent_context::PolicyException as WireException;
use ortho_config::{AgentCommand, AgentInput, InteractionMode};

use super::rule_levels_witnesses::{Witness, witness_for};
use super::tests::{command, context_with, input};
use crate::policy::config::rule_levels::{
    CONFIG_DUPLICATE_EXCEPTION, CONFIG_REDUNDANT_EXCEPTION, VOCABULARY_NONCANONICAL_FLAG,
    VOCABULARY_NONCANONICAL_VERB,
};
use crate::policy::{
    ExceptionKind, PolicyConfig, PolicyException, PolicyInputs, PolicyMode, evaluate::evaluate,
};
use pretty_assertions::assert_ne;

fn one_level(rule_id: &str, severity: crate::policy::PolicySeverity) -> PolicyInputs {
    let levels = crate::policy::RuleLevels::try_new([(rule_id, severity)])
        .expect("inventory identifier is valid");
    PolicyInputs::with_rule_levels(levels)
}

fn exceptions(names: &[&str]) -> PolicyConfig {
    PolicyConfig {
        mode: PolicyMode::Warn,
        exceptions: names
            .iter()
            .map(|name| PolicyException {
                kind: ExceptionKind::Verb,
                name: (*name).to_owned(),
                reason: format!("reason {name}"),
                command_path: None,
            })
            .collect(),
    }
}

fn format_input() -> AgentInput {
    let mut format = input("format", "string");
    format.enum_values = vec!["json".to_owned(), "yaml".to_owned()];
    format
}

fn export_command() -> AgentCommand {
    let mut cmd = command(
        &["demo", "export"],
        InteractionMode::NonInteractive,
        ortho_config::MutationEffect::ReadOnly,
    );
    cmd.inputs.push(format_input());
    cmd
}

#[test]
fn sibling_levels_are_independent_and_keep_their_defaults() {
    let config = exceptions(&["get", "get"]);
    let default_report = evaluate(&config, &PolicyInputs::default());
    assert_eq!(
        default_report.results.len(),
        3,
        "malformed, redundant and duplicate rows"
    );
    let mixed = evaluate(
        &config,
        &one_level(
            CONFIG_REDUNDANT_EXCEPTION,
            crate::policy::PolicySeverity::Deny,
        ),
    );
    let redundant = mixed
        .results
        .iter()
        .filter(|row| row.rule_id == CONFIG_REDUNDANT_EXCEPTION)
        .collect::<Vec<_>>();
    let duplicate = mixed
        .results
        .iter()
        .filter(|row| row.rule_id == CONFIG_DUPLICATE_EXCEPTION)
        .collect::<Vec<_>>();
    assert!(
        redundant
            .iter()
            .all(|row| row.severity == crate::policy::PolicySeverity::Deny),
        "matching rows use the configured level: {redundant:#?}"
    );
    assert!(
        duplicate
            .iter()
            .all(|row| row.severity == crate::policy::PolicySeverity::Warn),
        "sibling rows retain their default: {duplicate:#?}"
    );
}

#[test]
fn level_substitution_preserves_order_codes_messages_and_replacements() {
    let witness = Witness::Vocabulary(context_with(command(
        &["demo", "ls"],
        InteractionMode::NonInteractive,
        ortho_config::MutationEffect::ReadOnly,
    )));
    let empty = witness.evaluate(PolicyMode::Warn, &PolicyInputs::default());
    let promoted = witness.evaluate(
        PolicyMode::Warn,
        &one_level(
            VOCABULARY_NONCANONICAL_VERB,
            crate::policy::PolicySeverity::Deny,
        ),
    );
    let content = |report: &crate::policy::PolicyReport| {
        report
            .results
            .iter()
            .map(|row| {
                (
                    row.rule_id.clone(),
                    row.code.clone(),
                    row.message.clone(),
                    row.replacement.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(content(&empty), content(&promoted), "only severity changes");
    let promoted_row = promoted
        .results
        .first()
        .expect("promoted report has one row");
    assert_eq!(
        promoted_row.severity,
        crate::policy::PolicySeverity::Deny,
        "promoted"
    );
    assert_eq!(
        promoted_row.replacement.as_deref(),
        Some("list"),
        "replacement survives"
    );
    assert_eq!(promoted.summary.deny, 1, "summary counts deny");
    assert_eq!(promoted.summary.warn, 0, "summary does not keep warn");
}

#[test]
fn scoped_suppression_and_wrong_scope_findings_are_preserved() {
    let mut context = context_with(export_command());
    context.policy.exceptions = vec![WireException {
        kind: "flag".to_owned(),
        name: "--format".to_owned(),
        command_path: Some("demo export".to_owned()),
    }];
    let suppressed = Witness::Vocabulary(context.clone()).evaluate(
        PolicyMode::Deny,
        &one_level(
            VOCABULARY_NONCANONICAL_FLAG,
            crate::policy::PolicySeverity::Warn,
        ),
    );
    assert!(
        suppressed.results.is_empty(),
        "scoped suppression removes the finding before levels"
    );
    context
        .policy
        .exceptions
        .first_mut()
        .expect("one configured exception")
        .command_path = Some("demo delete".to_owned());
    let wrong_scope = Witness::Vocabulary(context).evaluate(
        PolicyMode::Deny,
        &one_level(
            VOCABULARY_NONCANONICAL_FLAG,
            crate::policy::PolicySeverity::Warn,
        ),
    );
    assert_eq!(
        wrong_scope.results.len(),
        1,
        "wrong scope does not suppress"
    );
    assert_eq!(
        wrong_scope
            .results
            .first()
            .expect("wrong scope has one row")
            .severity,
        crate::policy::PolicySeverity::Warn,
        "configured level"
    );
}

#[test]
fn repeated_findings_are_not_deduplicated_by_levels() {
    let config = exceptions(&["get", "get", "get"]);
    let promoted = evaluate(
        &config,
        &one_level(
            CONFIG_REDUNDANT_EXCEPTION,
            crate::policy::PolicySeverity::Deny,
        ),
    );
    assert_eq!(
        promoted
            .results
            .iter()
            .filter(|row| row.rule_id == CONFIG_REDUNDANT_EXCEPTION)
            .count(),
        3,
        "all redundant occurrences survive"
    );
    assert_eq!(
        promoted
            .results
            .iter()
            .filter(|row| row.rule_id == CONFIG_DUPLICATE_EXCEPTION)
            .count(),
        2,
        "duplicate occurrences keep their default"
    );
    assert_eq!(
        promoted.summary.total, 5,
        "no unrelated duplicate row is removed"
    );
}

#[test]
fn negative_control_wrong_level_and_dropped_repeats_differ_from_expected() {
    let config = PolicyConfig {
        mode: PolicyMode::Warn,
        exceptions: vec![
            PolicyException {
                kind: ExceptionKind::Flag,
                name: "--json".to_owned(),
                reason: "first".to_owned(),
                command_path: None,
            },
            PolicyException {
                kind: ExceptionKind::Flag,
                name: "--json".to_owned(),
                reason: "second".to_owned(),
                command_path: None,
            },
        ],
    };
    let actual = evaluate(
        &config,
        &one_level(
            CONFIG_REDUNDANT_EXCEPTION,
            crate::policy::PolicySeverity::Deny,
        ),
    );
    assert_eq!(
        actual.results.len(),
        3,
        "two redundant and one duplicate row"
    );
    let wrong_level = evaluate(
        &config,
        &one_level(
            CONFIG_DUPLICATE_EXCEPTION,
            crate::policy::PolicySeverity::Deny,
        ),
    );
    assert_ne!(
        actual.results, wrong_level.results,
        "sibling level changes the report"
    );
    let without_repeat = crate::policy::PolicyReport {
        results: actual.results.iter().take(1).cloned().collect(),
        ..actual.clone()
    };
    assert_ne!(
        actual.results.len(),
        without_repeat.results.len(),
        "dropped repeats fail count"
    );
    assert_eq!(
        witness_for(VOCABULARY_NONCANONICAL_VERB)
            .evaluate(PolicyMode::Warn, &PolicyInputs::default()),
        witness_for(VOCABULARY_NONCANONICAL_VERB)
            .evaluate(PolicyMode::Warn, &PolicyInputs::default()),
        "witness evaluation is deterministic"
    );
}
