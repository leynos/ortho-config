//! The bodies of the global-option properties, parameterised by checker.
//!
//! Each function takes `fn(&AgentContext, PolicyMode) -> PolicyReport` as its
//! first argument, so the same predicate runs against the real rule and
//! against a committed mutant. The `proptest!` wrappers in
//! [`super::global_options_proptests`] supply the generator; the control tests
//! supply a mutant.

use proptest::prelude::*;

use ortho_config::{AgentCommand, AgentContext, AgentInput, InteractionMode, MutationEffect};

use super::global_options_generators::{Checker, severity_of};
use super::global_options_oracle::oracle_report;
use super::global_options_proptests::{agree, comparable};
use crate::policy::{PolicyInputs, PolicyMode, PolicySeverity};

/// `INV-exact`: the report equals the model's, finding for finding.
pub fn check_findings_match_the_oracle(
    checker: Checker,
    context: &AgentContext,
) -> Result<(), TestCaseError> {
    for mode in [PolicyMode::Warn, PolicyMode::Deny] {
        let actual = checker(context, mode, &PolicyInputs::default());
        let expected = oracle_report(context, mode, severity_of(mode));
        prop_assert!(
            agree(&actual, &expected),
            "mode {:?}: report {:?} differs from the model's {:?}",
            mode,
            comparable(&actual),
            comparable(&expected)
        );
    }
    Ok(())
}

/// `INV-mode`: `off` is silent, and the two enforcing modes share findings.
pub fn check_the_mode_argument_alone_decides_severity(
    checker: Checker,
    context: &AgentContext,
) -> Result<(), TestCaseError> {
    let off = checker(context, PolicyMode::Off, &PolicyInputs::default());
    prop_assert!(off.results.is_empty(), "off mode produced findings");
    prop_assert_eq!(off.summary.total, 0);
    prop_assert_eq!(off.mode, PolicyMode::Off);

    let warn = checker(context, PolicyMode::Warn, &PolicyInputs::default());
    let deny = checker(context, PolicyMode::Deny, &PolicyInputs::default());
    prop_assert_eq!(
        comparable(&warn),
        comparable(&deny),
        "modes disagree on findings"
    );
    prop_assert!(
        warn.results
            .iter()
            .all(|finding| finding.severity == PolicySeverity::Warn),
        "warn mode must set warn severity"
    );
    prop_assert!(
        deny.results
            .iter()
            .all(|finding| finding.severity == PolicySeverity::Deny),
        "deny mode must set deny severity"
    );
    Ok(())
}

/// `INV-omission`: deleting inputs or commands never adds a finding.
pub fn check_omission_never_adds_a_finding(
    checker: Checker,
    context: &AgentContext,
    keep: usize,
) -> Result<(), TestCaseError> {
    let full = checker(context, PolicyMode::Deny, &PolicyInputs::default());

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
        trimmed
            .commands
            .truncate(trimmed.commands.len().saturating_sub(1));
    }
    let reduced = checker(&trimmed, PolicyMode::Deny, &PolicyInputs::default());
    prop_assert!(
        reduced.results.len() <= full.results.len(),
        "deleting inputs or commands added findings: {} -> {}",
        full.results.len(),
        reduced.results.len()
    );
    // A swap can keep the count and still add a finding, so compare the
    // multiset of findings: every reduced finding must occur in the full
    // report at least as often as it occurs in the reduced one.
    for finding in &reduced.results {
        let key = (finding.code.as_str(), finding.message.as_str());
        let available = full
            .results
            .iter()
            .filter(|other| (other.code.as_str(), other.message.as_str()) == key)
            .count();
        let needed = reduced
            .results
            .iter()
            .filter(|other| (other.code.as_str(), other.message.as_str()) == key)
            .count();
        prop_assert!(
            needed <= available,
            "deleting inputs replaced a finding with a different one: {}",
            finding.message
        );
    }
    Ok(())
}

/// A context declaring no glossary name has no findings.
pub fn check_a_context_without_glossary_names_is_silent(
    checker: Checker,
    commands: Vec<(Vec<String>, usize)>,
) -> Result<(), TestCaseError> {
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
                positional: None,
                value_name: None,
                short: None,
                last: false,
            });
        }
        context.commands.push(command);
    }
    let report = checker(&context, PolicyMode::Deny, &PolicyInputs::default());
    prop_assert!(
        report.results.is_empty(),
        "neutral names produced {:?}",
        comparable(&report)
    );
    Ok(())
}

/// `INV-exception`: adding an exception never adds a finding.
pub fn check_adding_an_exception_never_adds_a_finding(
    checker: Checker,
    context: &AgentContext,
    exception: ortho_config::agent_context::PolicyException,
) -> Result<(), TestCaseError> {
    let before = checker(context, PolicyMode::Deny, &PolicyInputs::default());
    let mut extended = context.clone();
    extended.policy.exceptions.push(exception);
    let after = checker(&extended, PolicyMode::Deny, &PolicyInputs::default());
    prop_assert!(
        after.results.len() <= before.results.len(),
        "an exception added findings: {} -> {}",
        before.results.len(),
        after.results.len()
    );
    Ok(())
}

/// `INV-locality`: with a shared exception set, appending commands only adds.
pub fn check_appending_commands_only_adds_findings(
    checker: Checker,
    left: AgentContext,
    right: AgentContext,
) -> Result<(), TestCaseError> {
    // The claim is stated for one shared exception set, because a global
    // exception in `B` would otherwise suppress a finding in `A`.
    let shared = left.policy.exceptions.clone();
    let mut first = left;
    first.policy.exceptions = shared.clone();
    let mut second = right;
    second.policy.exceptions = shared;

    let mut combined = first.clone();
    combined.commands.extend(second.commands.iter().cloned());

    let first_report = checker(&first, PolicyMode::Deny, &PolicyInputs::default());
    let second_report = checker(&second, PolicyMode::Deny, &PolicyInputs::default());
    let combined_report = checker(&combined, PolicyMode::Deny, &PolicyInputs::default());

    prop_assert!(
        combined_report.results.len() == first_report.results.len() + second_report.results.len(),
        "a shared exception suppressed a finding across the split: {} != {} + {}",
        combined_report.results.len(),
        first_report.results.len(),
        second_report.results.len()
    );
    Ok(())
}

/// `INV-order`: permuting commands with distinct paths changes nothing.
pub fn check_reversing_distinct_paths_preserves_the_report(
    checker: Checker,
    context: &AgentContext,
) -> Result<(), TestCaseError> {
    // Equal paths keep their context order, so only a context whose paths are
    // all distinct is invariant under reversal.
    let mut seen: Vec<&[String]> = Vec::new();
    for command in &context.commands {
        prop_assume!(!seen.contains(&command.path.as_slice()));
        seen.push(command.path.as_slice());
    }

    let forward = checker(context, PolicyMode::Deny, &PolicyInputs::default());
    let mut reversed = context.clone();
    reversed.commands.reverse();
    let backward = checker(&reversed, PolicyMode::Deny, &PolicyInputs::default());

    prop_assert_eq!(comparable(&forward), comparable(&backward));
    Ok(())
}

/// `INV-no-echo`: declared values never reach a finding's text.
///
/// The marker is added only to inputs that already declare values. Adding a
/// foreign member to an enumerated set changes neither `ident(c) ⊆ S` nor
/// whether `json` is present, so every verdict is unchanged and the two reports
/// line up finding for finding. Adding a value to an undeclared input would
/// not: it can turn `Other` into `Enumerated`, which is counter-evidence for
/// structured output, so those inputs are left alone.
pub fn check_findings_never_echo_declared_values(
    checker: Checker,
    context: &AgentContext,
    marker: &str,
) -> Result<(), TestCaseError> {
    let mut annotated_context = context.clone();
    for command in &mut annotated_context.commands {
        for input in &mut command.inputs {
            let is_already_enumerated =
                input.value_type.as_deref() != Some("bool") && !input.enum_values.is_empty();
            if is_already_enumerated {
                input.enum_values.push(marker.to_owned());
            }
        }
    }
    let plain = checker(context, PolicyMode::Deny, &PolicyInputs::default());
    let annotated = checker(
        &annotated_context,
        PolicyMode::Deny,
        &PolicyInputs::default(),
    );

    prop_assert!(
        !annotated
            .results
            .iter()
            .any(|finding| finding.message.contains(marker)),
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
    Ok(())
}

/// The context is never modified by a check.
pub fn check_checking_does_not_mutate_the_context(
    checker: Checker,
    context: &AgentContext,
) -> Result<(), TestCaseError> {
    let before = context.clone();
    let _report = checker(context, PolicyMode::Deny, &PolicyInputs::default());
    prop_assert_eq!(context, &before);
    Ok(())
}

/// Returns a foreign value's declaration plus `json`.
/// Returns a foreign value's declaration plus `json`.
fn declared_values(value: Option<&String>) -> Vec<String> {
    let mut values: Vec<String> = value.cloned().into_iter().collect();
    values.push("json".to_owned());
    values
}

/// Replacing a foreign declared value with another changes nothing.
pub fn check_foreign_declared_values_do_not_matter(
    checker: Checker,
    foreign: Option<&String>,
    other: Option<&String>,
) -> Result<(), TestCaseError> {
    let build = |value: Option<&String>| {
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
            enum_values: declared_values(value),
            positional: None,
            value_name: None,
            short: None,
            last: false,
        });
        context.commands.push(command);
        context
    };
    let first = build(foreign);
    let second = build(other);
    prop_assert_eq!(
        comparable(&checker(&first, PolicyMode::Deny, &PolicyInputs::default())),
        comparable(&checker(
            &second,
            PolicyMode::Deny,
            &PolicyInputs::default()
        ))
    );
    Ok(())
}
