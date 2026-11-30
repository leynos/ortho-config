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
use super::global_options_oracle::oracle_report;
use super::global_options_proptests::comparable;
use crate::policy::{PolicyMode, PolicySeverity};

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
        comparable(&check_global_options(&context, PolicyMode::Deny)),
        comparable(&ignores_scope(&context, PolicyMode::Deny)),
        "an unscoped exception matches either way"
    );

    if let Some(exception) = context.policy.exceptions.first_mut() {
        exception.command_path = Some("demo build".to_owned());
    }
    let real = check_global_options(&context, PolicyMode::Deny);
    let mutant = ignores_scope(&context, PolicyMode::Deny);
    assert_eq!(
        real.results.len(),
        1,
        "the real checker keeps `demo render`"
    );
    assert!(
        mutant.results.is_empty(),
        "the mutant lets one command's exception cover another"
    );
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
        comparable(&check_global_options(&context, PolicyMode::Deny)),
        comparable(&ignores_kind(&context, PolicyMode::Deny)),
        "a flag exception matches either way"
    );

    if let Some(exception) = context.policy.exceptions.first_mut() {
        exception.kind = "verb".to_owned();
    }
    assert_eq!(
        check_global_options(&context, PolicyMode::Deny)
            .results
            .len(),
        1,
        "the real checker honours the kind"
    );
    assert!(
        ignores_kind(&context, PolicyMode::Deny).results.is_empty(),
        "the mutant lets a verb exception cover a flag"
    );
}

/// Prefix matching is rejected: an exception for `--no` covers nothing.
#[test]
fn prefix_matching_is_rejected_by_exception() {
    let mut context = root_context("--no-emoji", Some("bool"), &["demo"]);
    context.policy.exceptions.push(PolicyException {
        kind: "flag".to_owned(),
        name: "--no".to_owned(),
        command_path: None,
    });

    let real = check_global_options(&context, PolicyMode::Deny);
    let mutant = scope_by_prefix(&context, PolicyMode::Deny);
    assert_eq!(real.results.len(), 1, "names compare exactly");
    assert!(
        mutant.results.is_empty(),
        "the mutant accepts a prefix as a match"
    );
}

/// Promoting every nested command to the root is rejected by `INV-exact`.
#[test]
fn any_boolean_is_evidence_is_rejected_by_exactness() {
    let nested = root_context("--silent", Some("bool"), &["demo", "quiet"]);
    let real = check_global_options(&nested, PolicyMode::Deny);
    let model = oracle_report(&nested, PolicyMode::Deny, PolicySeverity::Deny);
    assert_eq!(comparable(&real), comparable(&model));
    assert!(
        real.results.is_empty(),
        "a nested single-word boolean is silent"
    );
    assert_eq!(
        any_boolean_is_evidence(&nested, PolicyMode::Deny)
            .results
            .len(),
        1,
        "the mutant treats every nested command as the root"
    );
}

/// Treating an empty identifying set as universal is rejected by `INV-exact`.
#[test]
fn empty_identifying_set_is_rejected_by_exactness() {
    let nested = root_context("--columns", Some("string"), &["demo", "export"]);
    let real = check_global_options(&nested, PolicyMode::Deny);
    assert!(
        real.results.is_empty(),
        "`--columns` without values is silent"
    );

    let mut valued = nested.clone();
    first_command(&mut valued)
        .inputs
        .first_mut()
        .expect("the control declares one input")
        .enum_values
        .push("any".to_owned());
    assert!(
        check_global_options(&valued, PolicyMode::Deny)
            .results
            .is_empty(),
        "a valued nested `--columns` is still not evidence: width has no identifying values"
    );
    assert_eq!(
        any_enumeration_is_evidence(&valued, PolicyMode::Deny)
            .results
            .len(),
        1,
        "the mutant treats the valued input as evidence and reports it"
    );
}

/// Dropping the boolean rule is rejected by `INV-exact`.
#[test]
fn drops_the_boolean_rule_is_rejected_by_exactness() {
    let boolean = root_context("--progress", Some("bool"), &["demo"]);
    let real = check_global_options(&boolean, PolicyMode::Deny);
    assert_eq!(
        real.results.first().map(|finding| finding.code.as_str()),
        Some("global_option_value"),
        "the real checker reports boolean `--progress`"
    );
    assert!(
        drops_the_boolean_rule(&boolean, PolicyMode::Deny)
            .results
            .is_empty(),
        "the mutant drops the finding"
    );
}
