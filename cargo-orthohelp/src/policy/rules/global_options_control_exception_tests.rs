//! Control tests for exception matching and classifier exactness.
//!
//! Split from [`super::global_options_control_tests`] to keep each module
//! within the repository's size limit. Every test here shows its mutant
//! agreeing with the real checker on a neighbour before rejecting it on the
//! input that exercises the defect.

use ortho_config::AgentContext;
use ortho_config::agent_context::PolicyException;

use super::global_options::check_global_options;
use super::global_options_control_tests::first_command;
use super::global_options_controls::{
    any_boolean_is_evidence, any_enumeration_is_evidence, drops_the_boolean_rule, ignores_kind,
    ignores_scope, root_context, scope_by_prefix,
};
use super::global_options_exception_checks::check_exception_suppresses_exactly;
use super::global_options_oracle::oracle_report;
use super::global_options_property_checks::check_findings_match_the_oracle;
use super::global_options_proptests::comparable;
use crate::policy::{PolicyInputs, PolicyMode, PolicySeverity};

/// The scope-ignoring mutant agrees when no exception is scoped and is rejected
/// by `INV-exception` when one is.
#[test]
fn ignores_scope_is_rejected_by_exception() {
    let mut context = AgentContext::new("control");
    for path in [&["demo", "build"][..], &["demo", "render"][..]] {
        let mut single = root_context("--no-emoji", Some("bool"), path);
        context.commands.append(&mut single.commands);
    }
    context.policy.exceptions.push(PolicyException {
        kind: "flag".to_owned(),
        name: "--no-emoji".to_owned(),
        command_path: None,
    });
    assert_eq!(
        comparable(&check_global_options(
            &context,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        comparable(&ignores_scope(
            &context,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        "an unscoped exception matches either way"
    );

    if let Some(exception) = context.policy.exceptions.first_mut() {
        exception.command_path = Some("demo build".to_owned());
    }
    let real = check_global_options(&context, PolicyMode::Deny, &PolicyInputs::default());
    let mutant = ignores_scope(&context, PolicyMode::Deny, &PolicyInputs::default());
    assert_eq!(
        real.results.len(),
        1,
        "the real checker keeps `demo render`"
    );
    assert!(
        mutant.results.is_empty(),
        "the mutant lets one command's exception cover another"
    );
    let mut pristine = context.clone();
    pristine.policy.exceptions.clear();
    assert!(
        check_exception_suppresses_exactly(check_global_options, &pristine).is_ok(),
        "the real checker satisfies the exact-exception predicate"
    );
    match check_exception_suppresses_exactly(ignores_scope, &pristine) {
        Ok(()) => panic!("the exact-exception predicate must reject the scope-ignoring mutant"),
        Err(error) => assert!(
            format!("{error:?}").contains("suppress nothing"),
            "the rejection must name the exact-suppression rule, got {error:?}"
        ),
    }
}

/// The kind-ignoring mutant is rejected by `INV-exception`.
#[test]
fn ignores_kind_is_rejected_by_exception() {
    let mut context = root_context("--no-emoji", Some("bool"), &["demo"]);
    context.policy.exceptions.push(PolicyException {
        kind: "flag".to_owned(),
        name: "--no-emoji".to_owned(),
        command_path: None,
    });
    assert_eq!(
        comparable(&check_global_options(
            &context,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        comparable(&ignores_kind(
            &context,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        "a flag exception matches either way"
    );

    if let Some(exception) = context.policy.exceptions.first_mut() {
        exception.kind = "verb".to_owned();
    }
    assert_eq!(
        check_global_options(&context, PolicyMode::Deny, &PolicyInputs::default())
            .results
            .len(),
        1,
        "the real checker honours the kind"
    );
    assert!(
        ignores_kind(&context, PolicyMode::Deny, &PolicyInputs::default())
            .results
            .is_empty(),
        "the mutant lets a verb exception cover a flag"
    );
    let mut pristine = context.clone();
    pristine.policy.exceptions.clear();
    assert!(
        check_exception_suppresses_exactly(check_global_options, &pristine).is_ok(),
        "the real checker satisfies the exact-exception predicate"
    );
    match check_exception_suppresses_exactly(ignores_kind, &pristine) {
        Ok(()) => panic!("the exact-exception predicate must reject the kind-ignoring mutant"),
        Err(error) => assert!(
            format!("{error:?}").contains("suppress nothing"),
            "the rejection must name the exact-suppression rule, got {error:?}"
        ),
    }
}

/// Prefix matching is rejected: an exception for `--no` covers nothing.
///
/// The control first shows the real checker and the mutant agreeing where the
/// exception name equals the spelling, so the rejection below is about the
/// prefix rule rather than about the mutant being a different function.
#[test]
fn prefix_matching_is_rejected_by_exception() {
    let mut context = root_context("--no-emoji", Some("bool"), &["demo"]);
    context.policy.exceptions.push(PolicyException {
        kind: "flag".to_owned(),
        name: "--no-emoji".to_owned(),
        command_path: None,
    });

    let real = check_global_options(&context, PolicyMode::Deny, &PolicyInputs::default());
    let mutant = scope_by_prefix(&context, PolicyMode::Deny, &PolicyInputs::default());
    assert_eq!(
        comparable(&real),
        comparable(&mutant),
        "the control must start agreed when the name matches exactly"
    );
    assert!(
        real.results.is_empty(),
        "an exactly named exception suppresses the finding"
    );

    if let Some(exception) = context.policy.exceptions.first_mut() {
        exception.name = "--no".to_owned();
    }
    let neighbour = context.clone();
    let mut pristine = neighbour.clone();
    pristine.policy.exceptions.clear();
    assert!(
        check_exception_suppresses_exactly(check_global_options, &pristine).is_ok(),
        "the real checker satisfies the exact-exception predicate"
    );
    let real_after = check_global_options(&context, PolicyMode::Deny, &PolicyInputs::default());
    let mutant_after = scope_by_prefix(&context, PolicyMode::Deny, &PolicyInputs::default());
    assert_eq!(real_after.results.len(), 1, "names compare exactly");
    assert!(
        mutant_after.results.is_empty(),
        "the mutant accepts a prefix as a match"
    );
    match check_exception_suppresses_exactly(scope_by_prefix, &pristine) {
        Ok(()) => panic!("the exact-exception predicate must reject the prefix-matching mutant"),
        Err(error) => assert!(
            format!("{error:?}").contains("suppress nothing"),
            "the rejection must name the exact-suppression rule, got {error:?}"
        ),
    }
}

/// Promoting every nested command to the root is rejected by `INV-exact`.
#[test]
fn any_boolean_is_evidence_is_rejected_by_exactness() {
    let root = root_context("--progress", Some("bool"), &["demo"]);
    assert_eq!(
        comparable(&check_global_options(
            &root,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        comparable(&any_boolean_is_evidence(
            &root,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        "promoting a root command changes nothing, so the control starts agreed"
    );

    let nested = root_context("--silent", Some("bool"), &["demo", "quiet"]);
    let real = check_global_options(&nested, PolicyMode::Deny, &PolicyInputs::default());
    let model = oracle_report(&nested, PolicyMode::Deny, PolicySeverity::Deny);
    assert_eq!(comparable(&real), comparable(&model));
    assert!(
        real.results.is_empty(),
        "a nested single-word boolean is silent"
    );
    assert_eq!(
        any_boolean_is_evidence(&nested, PolicyMode::Deny, &PolicyInputs::default())
            .results
            .len(),
        1,
        "the mutant treats every nested command as the root"
    );
    assert!(
        check_findings_match_the_oracle(check_global_options, &nested).is_ok(),
        "the real checker satisfies exactness on this input"
    );
    match check_findings_match_the_oracle(any_boolean_is_evidence, &nested) {
        Ok(()) => panic!("the exactness predicate must reject the mutant"),
        Err(error) => assert!(
            format!("{error:?}").contains("differs from the model"),
            "the rejection must name the exactness rule, got {error:?}"
        ),
    }
}

/// Treating an empty identifying set as universal is rejected by `INV-exact`.
#[test]
fn empty_identifying_set_is_rejected_by_exactness() {
    let nested = root_context("--columns", Some("string"), &["demo", "export"]);
    let real = check_global_options(&nested, PolicyMode::Deny, &PolicyInputs::default());
    assert!(
        real.results.is_empty(),
        "`--columns` without values is silent"
    );
    assert_eq!(
        comparable(&real),
        comparable(&any_enumeration_is_evidence(
            &nested,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        "an unvalued declaration is not evidence for either checker"
    );

    let mut valued = nested.clone();
    first_command(&mut valued)
        .inputs
        .first_mut()
        .expect("the control declares one input")
        .enum_values
        .push("any".to_owned());
    assert!(
        check_global_options(&valued, PolicyMode::Deny, &PolicyInputs::default())
            .results
            .is_empty(),
        "a valued nested `--columns` is still not evidence: width has no identifying values"
    );
    assert_eq!(
        any_enumeration_is_evidence(&valued, PolicyMode::Deny, &PolicyInputs::default())
            .results
            .len(),
        1,
        "the mutant treats the valued input as evidence and reports it"
    );
    match check_findings_match_the_oracle(any_enumeration_is_evidence, &valued) {
        Ok(()) => panic!("the exactness predicate must reject the mutant"),
        Err(error) => assert!(
            format!("{error:?}").contains("differs from the model"),
            "the rejection must name the exactness rule, got {error:?}"
        ),
    }
}

/// Dropping the boolean rule is rejected by `INV-exact`.
#[test]
fn drops_the_boolean_rule_is_rejected_by_exactness() {
    let near_miss = root_context("--colour-policy", None, &["demo"]);
    assert_eq!(
        comparable(&check_global_options(
            &near_miss,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        comparable(&drops_the_boolean_rule(
            &near_miss,
            PolicyMode::Deny,
            &PolicyInputs::default()
        )),
        "with only a near miss there is no boolean finding to drop"
    );

    let boolean = root_context("--progress", Some("bool"), &["demo"]);
    let real = check_global_options(&boolean, PolicyMode::Deny, &PolicyInputs::default());
    assert_eq!(
        real.results.first().map(|finding| finding.code.as_str()),
        Some("global_option_value"),
        "the real checker reports boolean `--progress`"
    );
    assert!(
        drops_the_boolean_rule(&boolean, PolicyMode::Deny, &PolicyInputs::default())
            .results
            .is_empty(),
        "the mutant drops the finding"
    );
    assert!(
        check_findings_match_the_oracle(check_global_options, &boolean).is_ok(),
        "the real checker satisfies exactness on this input"
    );
    match check_findings_match_the_oracle(drops_the_boolean_rule, &boolean) {
        Ok(()) => panic!("the exactness predicate must reject the mutant"),
        Err(error) => assert!(
            format!("{error:?}").contains("differs from the model"),
            "the rejection must name the exactness rule, got {error:?}"
        ),
    }
}
