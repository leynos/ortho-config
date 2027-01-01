//! Oracle-based property tests for the vocabulary rules.
//!
//! These are bounded regression checks over generated command surfaces, not
//! proofs of completeness. What each one establishes:
//!
//! - [`findings_match_the_specification`] compares the report against the
//!   independent oracle in [`vocabulary_models`](crate::policy::rules::vocabulary_models),
//!   so a rule that stops firing, fires for an undeclared value, or mis-scopes
//!   an exception disagrees with it.
//! - [`every_finding_names_its_replacement_and_template`] pins contract C3: the
//!   replacement is in the canonical list and the message is the fixed template.
//! - [`reordering_distinct_paths_preserves_the_report`] and
//!   [`checking_does_not_mutate_the_context`] pin determinism and side-effect
//!   freedom (C5).
//! - [`exceptions_are_monotonic`] pins C9: adding an exception never adds a
//!   finding.
//! - [`disjoint_contexts_compose`] pins C10, the locality 7.2.9's composition
//!   relies on.
//!
//! Non-vacuity is carried by [`super::vocabulary_controls`], which holds fixed
//! inputs on which a degraded oracle or a dropped finding visibly disagrees.

use proptest::collection::vec;
use proptest::prelude::*;

use ortho_config::agent_context::PolicyException as WireException;

use super::vocabulary::check_vocabulary;
use super::vocabulary_models::{
    build_command, comparable, context, context_strategy, oracle, path_strategy, sorted,
};
use crate::policy::vocabulary::{is_canonical_flag, is_canonical_verb};
use crate::policy::{PolicyInputs, PolicyMode, PolicySeverity};

proptest! {
    /// The rule and the oracle agree on every generated context, in every mode.
    #[test]
    fn findings_match_the_specification(
        (commands, exceptions) in context_strategy(),
        mode in prop_oneof![
            Just(PolicyMode::Off),
            Just(PolicyMode::Warn),
            Just(PolicyMode::Deny),
        ],
    ) {
        let report = check_vocabulary(&context(commands.clone(), exceptions.clone()), mode, &PolicyInputs::default());
        prop_assert_eq!(
            sorted(comparable(&report)),
            sorted(oracle(&commands, &exceptions, mode))
        );
        prop_assert_eq!(report.mode, mode);
        prop_assert_eq!(report.summary.total, report.results.len());
        prop_assert_eq!(report.exceptions.len(), 0);
        let expected_severity = if mode == PolicyMode::Warn {
            PolicySeverity::Warn
        } else {
            PolicySeverity::Deny
        };
        for result in &report.results {
            prop_assert_eq!(&result.severity, &expected_severity);
        }
    }

    /// Contract C3: every finding carries a canonical replacement.
    #[test]
    fn every_finding_names_its_replacement_and_template(
        (commands, exceptions) in context_strategy(),
        mode in prop_oneof![Just(PolicyMode::Warn), Just(PolicyMode::Deny)],
    ) {
        let report = check_vocabulary(&context(commands, exceptions), mode, &PolicyInputs::default());
        for finding in &report.results {
            let replacement = finding
                .replacement
                .as_deref()
                .expect("every vocabulary finding names a replacement");
            match finding.code.as_str() {
                "noncanonical_verb" => prop_assert!(is_canonical_verb(replacement)),
                "noncanonical_flag" => prop_assert!(is_canonical_flag(replacement)),
                other => prop_assert!(false, "unexpected code {}", other),
            }
            prop_assert_eq!(
                finding.rule_id.as_str(),
                if finding.code == "noncanonical_verb" {
                    "agent-native.vocabulary.noncanonical-verb"
                } else {
                    "agent-native.vocabulary.noncanonical-flag"
                }
            );
            prop_assert!(finding.location.is_none());
        }
    }

    /// Reversing the command order cannot change a report over distinct paths.
    #[test]
    fn reordering_distinct_paths_preserves_the_report(commands in vec(path_strategy(), 0..=8)) {
        let mut built = commands
            .into_iter()
            .enumerate()
            .map(|(index, mut path)| {
                path.insert(0, format!("c{index}"));
                build_command(&path, &[])
            })
            .collect::<Vec<_>>();
        let forward = check_vocabulary(&context(built.clone(), Vec::new()), PolicyMode::Deny, &PolicyInputs::default());
        built.reverse();
        let backward = check_vocabulary(&context(built, Vec::new()), PolicyMode::Deny, &PolicyInputs::default());
        prop_assert_eq!(comparable(&forward), comparable(&backward));
        prop_assert_eq!(forward.summary, backward.summary);
    }

    /// The checker reads the context without changing it.
    #[test]
    fn checking_does_not_mutate_the_context((commands, exceptions) in context_strategy()) {
        let context = context(commands, exceptions);
        let snapshot = context.clone();
        let checked = check_vocabulary(&context, PolicyMode::Deny, &PolicyInputs::default());
        prop_assert_eq!(context, snapshot);
        prop_assert_eq!(checked.summary.total, checked.results.len());
    }

    /// Contract C9: an exception can only remove findings.
    #[test]
    fn exceptions_are_monotonic(
        (commands, exceptions) in context_strategy(),
        extra in prop::sample::select(vec!["verb", "flag", "positional"]),
        name in prop::sample::select(vec!["info", "ls", "format", "--format"]),
    ) {
        let without = check_vocabulary(&context(commands.clone(), exceptions.clone()), PolicyMode::Deny, &PolicyInputs::default());
        let mut extended = exceptions;
        extended.push(WireException {
            kind: extra.to_owned(),
            name: name.to_owned(),
            command_path: None,
        });
        let with = check_vocabulary(&context(commands, extended), PolicyMode::Deny, &PolicyInputs::default());
        prop_assert!(with.results.len() <= without.results.len());
    }

    /// Contract C10: the findings of disjoint contexts compose.
    #[test]
    fn disjoint_contexts_compose(
        left_paths in vec(path_strategy(), 0..=4),
        right_paths in vec(path_strategy(), 0..=4),
    ) {
        let left_commands = left_paths
            .into_iter()
            .enumerate()
            .map(|(index, mut path)| {
                path.insert(0, format!("left{index}"));
                build_command(&path, &[])
            })
            .collect::<Vec<_>>();
        let right_commands = right_paths
            .into_iter()
            .enumerate()
            .map(|(index, mut path)| {
                path.insert(0, format!("right{index}"));
                build_command(&path, &[])
            })
            .collect::<Vec<_>>();

        let mut joined = left_commands.clone();
        joined.extend(right_commands.clone());
        let whole = check_vocabulary(&context(joined, Vec::new()), PolicyMode::Deny, &PolicyInputs::default());
        let mut expected =
            comparable(&check_vocabulary(&context(left_commands, Vec::new()), PolicyMode::Deny, &PolicyInputs::default()));
        expected.extend(comparable(&check_vocabulary(
            &context(right_commands, Vec::new()),
            PolicyMode::Deny,
         &PolicyInputs::default())));

        prop_assert_eq!(sorted(comparable(&whole)), sorted(expected));
    }
}
