//! Control tests: each shows its mutant agrees on a neighbour, then is rejected.
//!
//! A property that compares a checker with an oracle only means something if
//! breaking the checker breaks the property. Every test here fixes one input,
//! shows the real checker and the mutant agree there, and then shows the mutant
//! fails on the input that exercises its defect. The mutants themselves live in
//! [`super::global_options_controls`].

use ortho_config::{AgentContext, AgentInput};

use super::global_options::check_global_options;
use super::global_options_controls::{
    conditional_near_miss, deduplicates_across_commands, echoes_declared_values,
    reads_the_context_mode, reports_a_missing_option, root_context, skips_the_sort,
};
use super::global_options_oracle::oracle_report;
use super::global_options_property_checks::{
    check_a_context_without_glossary_names_is_silent, check_appending_commands_only_adds_findings,
    check_findings_never_echo_declared_values, check_omission_never_adds_a_finding,
    check_reversing_distinct_paths_preserves_the_report,
    check_the_mode_argument_alone_decides_severity,
};
use super::global_options_proptests::comparable;
use crate::policy::{PolicyInputs, PolicyMode, PolicySeverity};

// ---------------------------------------------------------------------------
// Control tests: agreement on a neighbour, rejection on the defect input.
// ---------------------------------------------------------------------------

/// Returns the first command of a context, which every control builds.
pub(super) fn first_command(context: &mut AgentContext) -> &mut ortho_config::AgentCommand {
    context
        .commands
        .first_mut()
        .expect("a control context always declares one command")
}

/// The real checker and its oracle agree on the neighbour of the omission
/// control, so the control's rejection is about omission and not about `--from`.
#[test]
fn absorbing_exception_control_agrees_on_a_neighbour() {
    let context = root_context("--colour-policy", None, &["demo"]);
    let real = check_global_options(&context, PolicyMode::Deny, &PolicyInputs::default());
    let model = oracle_report(&context, PolicyMode::Deny, PolicySeverity::Deny);

    assert_eq!(comparable(&real), comparable(&model));
    assert_eq!(
        real.results.len(),
        1,
        "the neighbour is a reported near miss"
    );
}

/// The absent-concept mutant is rejected by `INV-omission`: a context that
/// declares nothing is reported with a finding.
#[test]
fn reports_a_missing_option_is_rejected_by_omission() {
    let canonical = root_context("--emoji", Some("string"), &["demo"]);
    assert_eq!(
        comparable(&check_global_options(
            &canonical,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        comparable(&reports_a_missing_option(
            &canonical,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        "a context declaring the canonical emoji option is silent for both checkers"
    );

    let silent = AgentContext::new("control");
    let neighbour = check_global_options(&silent, PolicyMode::Deny, &PolicyInputs::default());

    assert!(
        neighbour.results.is_empty(),
        "the real checker reports nothing for an empty context"
    );
    assert_eq!(
        reports_a_missing_option(&silent, PolicyMode::Deny, &PolicyInputs::default())
            .results
            .len(),
        1,
        "the mutant invents a finding from nothing, so deletion would add one"
    );
    let neutral = vec![(vec!["demo".to_owned()], 0_usize)];
    assert!(
        check_a_context_without_glossary_names_is_silent(check_global_options, neutral.clone())
            .is_ok(),
        "the real checker satisfies the silence predicate on neutral commands"
    );
    assert!(
        check_a_context_without_glossary_names_is_silent(reports_a_missing_option, neutral)
            .is_err(),
        "the silence predicate must reject the invented-finding mutant"
    );
}

/// The conditional mutant is rejected: adding the canonical sibling removes a
/// finding, so the report is not a function of the declarations present.
#[test]
fn conditional_near_miss_is_rejected_by_omission() {
    let without = root_context("--no-emoji", Some("bool"), &["demo"]);
    let canonical = root_context("--emoji", Some("string"), &["demo"]);
    assert_eq!(
        comparable(&check_global_options(
            &canonical,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        comparable(&conditional_near_miss(
            &canonical,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        "with only the canonical option both checkers are silent"
    );
    let mut with = without.clone();
    first_command(&mut with).inputs.push(AgentInput {
        name: "emoji".to_owned(),
        long: Some("--emoji".to_owned()),
        value_type: Some("string".to_owned()),
        required: false,
        default: None,
        enum_values: Vec::new(),
        positional: None,
        value_name: None,
        short: None,
        last: false,
    });

    // Retaining only the `--no-emoji` input (index 1, so no command is
    // truncated) leaves the mutant reporting a finding the full context lacks.
    let mut ordered = with.clone();
    if let Some(command) = ordered.commands.first_mut() {
        command.inputs.reverse();
    }
    assert!(
        check_omission_never_adds_a_finding(conditional_near_miss, &ordered, 1).is_err(),
        "the omission predicate must reject a mutant whose finding depends on another input"
    );
    let mutant_before = conditional_near_miss(&without, PolicyMode::Deny, &PolicyInputs::default());
    let mutant_after = conditional_near_miss(&with, PolicyMode::Deny, &PolicyInputs::default());
    assert_eq!(mutant_before.results.len(), 1);
    assert_eq!(
        mutant_after.results.len(),
        0,
        "the mutant's verdict depends on an option the finding is not about"
    );
}

/// The deduplicating mutant is rejected by `INV-locality`.
#[test]
fn deduplicates_across_commands_is_rejected_by_locality() {
    let one_command = root_context("--no-emoji", Some("bool"), &["demo"]);
    assert_eq!(
        comparable(&check_global_options(
            &one_command,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        comparable(&deduplicates_across_commands(
            &one_command,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        "one command has one finding, so deduplication changes nothing"
    );

    let mut context = AgentContext::new("control");
    for path in [&["demo", "build"][..], &["demo", "render"][..]] {
        let mut single = root_context("--no-emoji", Some("bool"), path);
        context.commands.append(&mut single.commands);
    }

    let real = check_global_options(&context, PolicyMode::Deny, &PolicyInputs::default());
    let mutant = deduplicates_across_commands(&context, PolicyMode::Deny, &PolicyInputs::default());
    assert_eq!(
        real.results.len(),
        2,
        "the real checker reports both commands"
    );
    assert_eq!(
        mutant.results.len(),
        1,
        "the mutant loses one command's finding"
    );
    let mut left = AgentContext::new("control");
    left.commands.extend(context.commands.first().cloned());
    let mut right = AgentContext::new("control");
    right.commands.extend(context.commands.get(1).cloned());
    assert!(
        check_appending_commands_only_adds_findings(
            check_global_options,
            left.clone(),
            right.clone()
        )
        .is_ok(),
        "the real checker satisfies locality on the split"
    );
    assert!(
        check_appending_commands_only_adds_findings(deduplicates_across_commands, left, right)
            .is_err(),
        "the locality predicate must reject the deduplicating mutant"
    );
}

/// The unsorted mutant agrees on a single command and is rejected by
/// `INV-order` on two commands whose context order is not path order.
#[test]
fn skips_the_sort_is_rejected_by_order() {
    let single = root_context("--no-emoji", Some("bool"), &["demo"]);
    assert_eq!(
        comparable(&check_global_options(
            &single,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        comparable(&skips_the_sort(
            &single,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        "the control must start agreed on one command"
    );

    let mut context = AgentContext::new("control");
    let zebra = root_context("--no-emoji", Some("bool"), &["zebra"]);
    let alpha = root_context("--silent", Some("bool"), &["alpha"]);
    context.commands.extend(zebra.commands.iter().cloned());
    context.commands.extend(alpha.commands.iter().cloned());

    let real = check_global_options(&context, PolicyMode::Deny, &PolicyInputs::default());
    let mutant = skips_the_sort(&context, PolicyMode::Deny, &PolicyInputs::default());
    assert_eq!(
        real.results
            .first()
            .map(|finding| finding.message.contains("`alpha`")),
        Some(true),
        "the real checker sorts by path"
    );
    assert_eq!(
        (
            comparable(&real) == comparable(&mutant),
            check_reversing_distinct_paths_preserves_the_report(check_global_options, &context)
                .is_ok(),
            check_reversing_distinct_paths_preserves_the_report(skips_the_sort, &context).is_err(),
        ),
        (false, true, true),
        "the mutant must differ, the real checker pass, and the mutant be rejected"
    );
}

/// The echoing mutant agrees when no values are declared and is rejected by
/// `INV-no-echo` when they are.
#[test]
fn echoes_declared_values_is_rejected_by_no_echo() {
    let plain = root_context("--colour-policy", None, &["demo"]);
    assert_eq!(
        comparable(&check_global_options(
            &plain,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        comparable(&echoes_declared_values(
            &plain,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        "with no declared values there is nothing to echo"
    );

    let mut valued = plain.clone();
    first_command(&mut valued)
        .inputs
        .first_mut()
        .expect("the control declares one input")
        .enum_values
        .push("sekrit".to_owned());
    let real = check_global_options(&valued, PolicyMode::Deny, &PolicyInputs::default());
    let mutant = echoes_declared_values(&valued, PolicyMode::Deny, &PolicyInputs::default());
    let real_message = real
        .results
        .first()
        .map(|finding| finding.message.clone())
        .unwrap_or_default();
    let mutant_message = mutant
        .results
        .first()
        .map(|finding| finding.message.clone())
        .unwrap_or_default();
    assert_eq!(
        (
            real_message.contains("sekrit"),
            mutant_message.contains("sekrit"),
            check_findings_never_echo_declared_values(check_global_options, &valued, "sekrit")
                .is_ok(),
            check_findings_never_echo_declared_values(echoes_declared_values, &valued, "sekrit")
                .is_err(),
        ),
        (false, true, true, true),
        "the real checker must not echo, the mutant must, and only the mutant must be rejected"
    );
}

/// The context-mode mutant agrees when the two modes coincide and is rejected
/// by `INV-mode` when they differ.
#[test]
fn reads_the_context_mode_is_rejected_by_mode() {
    let mut context = root_context("--no-emoji", Some("bool"), &["demo"]);
    context.policy.agent_native = ortho_config::agent_context::PolicyMode::Deny;

    assert_eq!(
        comparable(&check_global_options(
            &context,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        comparable(&reads_the_context_mode(
            &context,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        "the control must start agreed when both modes are deny"
    );

    let mutant = reads_the_context_mode(&context, PolicyMode::Warn, &PolicyInputs::default());
    assert_eq!(
        (
            mutant.results.first().map(|finding| finding.severity),
            check_global_options(&context, PolicyMode::Warn, &PolicyInputs::default())
                .results
                .first()
                .map(|finding| finding.severity),
            check_the_mode_argument_alone_decides_severity(check_global_options, &context).is_ok(),
            check_the_mode_argument_alone_decides_severity(reads_the_context_mode, &context)
                .is_err(),
        ),
        (
            Some(PolicySeverity::Deny),
            Some(PolicySeverity::Warn),
            true,
            true,
        ),
        "the mutant must follow the context, the real checker the argument, and only the mutant be rejected"
    );
}

/// A comparator that drops, duplicates, or reorders a finding is rejected.
///
/// `INV-exact` compares ordered findings, so a comparison that ignored order or
/// count would pass every mutant above.
#[test]
fn comparator_controls_are_rejected() {
    let mut context = root_context("--no-emoji", Some("bool"), &["demo"]);
    first_command(&mut context).inputs.push(AgentInput {
        name: "silent".to_owned(),
        long: Some("silent".to_owned()),
        value_type: Some("bool".to_owned()),
        required: false,
        default: None,
        enum_values: Vec::new(),
        positional: None,
        value_name: None,
        short: None,
        last: false,
    });
    let report = check_global_options(&context, PolicyMode::Deny, &PolicyInputs::default());
    let expected = comparable(&report);
    assert_eq!(
        expected.len(),
        2,
        "two findings are needed to observe order"
    );

    let mut dropped = expected.clone();
    dropped.pop();
    let mut duplicated = expected.clone();
    duplicated.extend(expected.clone());
    let mut reordered = expected.clone();
    reordered.reverse();

    assert_eq!(
        (
            expected == dropped,
            expected == duplicated,
            expected == reordered,
            comparable(&super::global_options_controls::reversed(
                check_global_options(&context, PolicyMode::Deny, &PolicyInputs::default())
            )) == reordered,
        ),
        (false, false, false, true),
        "each comparator defect must change the findings, and reversing must reorder"
    );
}

/// The alias is the signature the properties use, so a change to it is a
/// compile error rather than a silent substitution.
const _: super::global_options_generators::Checker = check_global_options;
