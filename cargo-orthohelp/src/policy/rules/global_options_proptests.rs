//! Sampled property tests for the global option rules.
//!
//! These are bounded regression checks over generated contexts, not proofs. The
//! oracle they compare with lives in [`super::global_options_oracle`] and
//! restates the rules from the specification; the mutant checkers in
//! [`super::global_options_controls`] show that each property rejects a checker
//! that breaks its own claim, so none of them passes vacuously.
//!
//! Each property is written against `fn(&AgentContext, PolicyMode) ->
//! PolicyReport` so a control can substitute a mutant for the real checker
//! without rewriting the property.

use proptest::collection::vec;
use proptest::option;
use proptest::prelude::*;

use ortho_config::{AgentCommand, AgentContext, AgentInput, InteractionMode, MutationEffect};

use super::global_options::check_global_options;
use super::global_options_generators::{any_context, any_exception, any_path, severity_of};
use super::global_options_oracle::oracle_report;
use crate::policy::{PolicyMode, PolicyReport, PolicySeverity};

/// Returns the findings as comparable `(code, message, replacement)` triples.
pub fn comparable(report: &PolicyReport) -> Vec<(String, String, Option<String>)> {
    report
        .results
        .iter()
        .map(|finding| {
            (
                finding.code.clone(),
                finding.message.clone(),
                finding.replacement.clone(),
            )
        })
        .collect()
}

/// Returns whether two reports hold the same findings in the same order.
fn agree(actual: &PolicyReport, expected: &PolicyReport) -> bool {
    comparable(actual) == comparable(expected)
        && actual.summary == expected.summary
        && actual.vocabulary == expected.vocabulary
        && actual.mode == expected.mode
}

proptest! {
    /// `INV-exact`: the report equals the model's, finding for finding.
    #[test]
    fn findings_match_the_oracle(context in any_context()) {
        for mode in [PolicyMode::Warn, PolicyMode::Deny] {
            let actual = check_global_options(&context, mode);
            let expected = oracle_report(&context, mode, severity_of(mode));
            prop_assert!(
                agree(&actual, &expected),
                "mode {:?}: report {:?} differs from the model's {:?}",
                mode, comparable(&actual), comparable(&expected)
            );
        }
    }

    /// `INV-mode`: `off` is silent, and the two enforcing modes share findings.
    #[test]
    fn the_mode_argument_alone_decides_severity(context in any_context()) {
        let off = check_global_options(&context, PolicyMode::Off);
        prop_assert!(off.results.is_empty(), "off mode produced findings");
        prop_assert_eq!(off.summary.total, 0);
        prop_assert_eq!(off.mode, PolicyMode::Off);

        let warn = check_global_options(&context, PolicyMode::Warn);
        let deny = check_global_options(&context, PolicyMode::Deny);
        prop_assert_eq!(comparable(&warn), comparable(&deny), "modes disagree on findings");
        prop_assert!(
            warn.results.iter().all(|finding| finding.severity == PolicySeverity::Warn),
            "warn mode must set warn severity"
        );
        prop_assert!(
            deny.results.iter().all(|finding| finding.severity == PolicySeverity::Deny),
            "deny mode must set deny severity"
        );
    }

    /// `INV-omission`: deleting inputs or commands never adds a finding.
    #[test]
    fn omission_never_adds_a_finding(context in any_context(), keep in 0..4usize) {
        let full = check_global_options(&context, PolicyMode::Deny);

        let mut trimmed = context.clone();
        for command in &mut trimmed.commands {
            let mut index = 0;
            command.inputs.retain(|_| {
                let retained = index == keep;
                index += 1;
                retained
            });
        }
        if keep.is_multiple_of(3) {
            trimmed.commands.truncate(trimmed.commands.len().saturating_sub(1));
        }
        let reduced = check_global_options(&trimmed, PolicyMode::Deny);
        prop_assert!(
            reduced.results.len() <= full.results.len(),
            "deleting inputs or commands added findings: {} -> {}",
            full.results.len(), reduced.results.len()
        );
    }

    /// A context declaring no glossary name has no findings.
    #[test]
    fn a_context_without_glossary_names_is_silent(
        commands in vec((any_path(), 0..3usize), 0..3),
    ) {
        let mut context = AgentContext::new("neutral");
        for (path, count) in commands {
            let mut command = AgentCommand {
                path,
                summary: None,
                canonical_verb: None,
                inputs: Vec::new(),
                output_modes: Vec::new(),
                interaction_mode: InteractionMode::NonInteractive,
                mutation_effect: MutationEffect::ReadOnly,
                bypass_flag: None,
                dry_run_flag: None,
                async_submission: None,
                delivery_route: None,
                pagination: None,
                examples: Vec::new(),
                renderer: ortho_config::RendererContract::default(),
                output: None,
            };
            for index in 0..count {
                command.inputs.push(AgentInput {
                    name: format!("domain{index}"),
                    long: Some(format!("domain-{index}")),
                    value_type: Some("string".to_owned()),
                    required: false,
                    default: None,
                    enum_values: Vec::new(),
                });
            }
            context.commands.push(command);
        }
        let report = check_global_options(&context, PolicyMode::Deny);
        prop_assert!(report.results.is_empty(), "neutral names produced {:?}", comparable(&report));
    }

    /// `INV-exception`: adding an exception never adds a finding.
    #[test]
    fn adding_an_exception_never_adds_a_finding(context in any_context(), exception in any_exception()) {
        let before = check_global_options(&context, PolicyMode::Deny);
        let mut extended = context.clone();
        extended.policy.exceptions.push(exception);
        let after = check_global_options(&extended, PolicyMode::Deny);
        prop_assert!(
            after.results.len() <= before.results.len(),
            "an exception added findings: {} -> {}",
            before.results.len(), after.results.len()
        );
    }

    /// `INV-locality`: with a shared exception set, appending commands only adds.
    #[test]
    fn appending_commands_only_adds_findings(
        left in any_context(),
        right in any_context(),
    ) {
        // The claim is stated for one shared exception set, because a global
        // exception in `B` would otherwise suppress a finding in `A`.
        let shared = left.policy.exceptions.clone();
        let mut first = left.clone();
        first.policy.exceptions = shared.clone();
        let mut second = right;
        second.policy.exceptions = shared;

        let mut combined = first.clone();
        combined.commands.extend(second.commands.iter().cloned());

        let first_report = check_global_options(&first, PolicyMode::Deny);
        let second_report = check_global_options(&second, PolicyMode::Deny);
        let combined_report = check_global_options(&combined, PolicyMode::Deny);

        prop_assert!(
            combined_report.results.len() == first_report.results.len() + second_report.results.len(),
            "a shared exception suppressed a finding across the split: {} != {} + {}",
            combined_report.results.len(), first_report.results.len(), second_report.results.len()
        );
    }

    /// `INV-order`: permuting commands with distinct paths changes nothing.
    #[test]
    fn reversing_distinct_paths_preserves_the_report(context in any_context()) {
        // Equal paths keep their context order, so only a context whose paths
        // are all distinct is invariant under reversal.
        let mut seen: Vec<&[String]> = Vec::new();
        for command in &context.commands {
            prop_assume!(!seen.contains(&command.path.as_slice()));
            seen.push(command.path.as_slice());
        }

        let forward = check_global_options(&context, PolicyMode::Deny);
        let mut reversed = context.clone();
        reversed.commands.reverse();
        let backward = check_global_options(&reversed, PolicyMode::Deny);

        prop_assert_eq!(comparable(&forward), comparable(&backward));
    }

    /// `INV-no-echo`: declared values never reach a finding's text.
    ///
    /// The marker is added only to inputs that already declare values. Adding a
    /// foreign member to an enumerated set changes neither `ident(c) ⊆ S` nor
    /// whether `json` is present, so every verdict is unchanged and the two
    /// reports line up finding for finding. Adding a value to an undeclared
    /// input would not: it can turn `Other` into `Enumerated`, which is
    /// counter-evidence for structured output, so those inputs are left alone.
    #[test]
    fn findings_never_echo_declared_values(
        context in any_context(),
        marker in "[A-Z][a-z]{5,8}",
    ) {
        let mut marked = context.clone();
        for command in &mut marked.commands {
            for input in &mut command.inputs {
                let is_already_enumerated =
                    input.value_type.as_deref() != Some("bool") && !input.enum_values.is_empty();
                if is_already_enumerated {
                    input.enum_values.push(marker.clone());
                }
            }
        }
        let plain = check_global_options(&context, PolicyMode::Deny);
        let annotated = check_global_options(&marked, PolicyMode::Deny);

        prop_assert!(
            !annotated
                .results
                .iter()
                .any(|finding| finding.message.contains(&marker)),
            "a finding echoed a declared value"
        );
        prop_assert_eq!(
            plain.results.len(),
            annotated.results.len(),
            "the marker must not change how many findings a context produces"
        );
        for (before, after) in plain.results.iter().zip(annotated.results.iter()) {
            prop_assert_eq!(
                (&before.code, &before.message, &before.replacement),
                (&after.code, &after.message, &after.replacement),
                "findings must be identical in text and replacement"
            );
        }
    }

    /// The context is never modified by a check.
    #[test]
    fn checking_does_not_mutate_the_context(context in any_context()) {
        let before = context.clone();
        let _report = check_global_options(&context, PolicyMode::Deny);
        prop_assert_eq!(context, before);
    }

    /// Replacing a foreign declared value with another changes nothing.
    #[test]
    fn foreign_declared_values_do_not_matter(
        foreign in option::of("[a-z]{1,6}"),
        other in option::of("[a-z]{1,6}"),
    ) {
        let build = |value: &Option<String>| {
            let mut context = AgentContext::new("generated");
            let mut command = AgentCommand {
                path: vec!["demo".to_owned(), "report".to_owned()],
                summary: None,
                canonical_verb: None,
                inputs: Vec::new(),
                output_modes: Vec::new(),
                interaction_mode: InteractionMode::NonInteractive,
                mutation_effect: MutationEffect::ReadOnly,
                bypass_flag: None,
                dry_run_flag: None,
                async_submission: None,
                delivery_route: None,
                pagination: None,
                examples: Vec::new(),
                renderer: ortho_config::RendererContract::default(),
                output: None,
            };
            command.inputs.push(AgentInput {
                name: "field".to_owned(),
                long: Some("output-format".to_owned()),
                value_type: Some("string".to_owned()),
                required: false,
                default: None,
                enum_values: value
                    .iter()
                    .chain(std::iter::once(&"json".to_owned()))
                    .cloned()
                    .collect(),
            });
            context.commands.push(command);
            context
        };
        let first = build(&foreign);
        let second = build(&other);
        let first_report = check_global_options(&first, PolicyMode::Deny);
        let second_report = check_global_options(&second, PolicyMode::Deny);
        prop_assert_eq!(comparable(&first_report), comparable(&second_report));
    }
}
