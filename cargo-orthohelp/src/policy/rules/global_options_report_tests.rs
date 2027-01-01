//! Report-shape tests for the global option rules.
//!
//! These pin the serialized report and the matcher-friendly shape of the
//! findings. The projection and ordering cases live in
//! [`super::global_options_edge_tests`].

use googletest::prelude::*;
use insta::assert_snapshot;
use rstest::rstest;

use ortho_config::{AgentContext, InteractionMode, MutationEffect};

use super::global_options::check_global_options;
use super::global_options_tests::input_with;
use super::tests::{command, context_with};
use crate::policy::PolicyInputs;
use crate::policy::PolicyMode;

/// Both enforcing modes render as the documented wire shape.
///
/// One case per mode, with the snapshot named from the mode, so the two reports
/// are compared field for field and a change to either surfaces as a diff.
#[rstest]
#[case(PolicyMode::Warn)]
#[case(PolicyMode::Deny)]
fn global_options_report_snapshots_lock_each_mode(#[case] mode: PolicyMode) {
    let mut context = AgentContext::new("fixture");
    let mut root = command(
        &["demo"],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    root.inputs.push(input_with("no-emoji", Some("bool"), &[]));
    root.inputs.push(input_with("progress", Some("bool"), &[]));
    let mut nested = command(
        &["demo", "report"],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    nested.inputs.push(input_with(
        "output-format",
        Some("string"),
        &["json".to_owned(), "yaml".to_owned()],
    ));
    context.commands.push(root);
    context.commands.push(nested);

    let json = serde_json::to_string_pretty(&check_global_options(
        &context,
        mode,
        &PolicyInputs::default(),
    ))
    .expect("serialize the policy report");
    assert_snapshot!(format!("global_options_report__{mode}"), json);
}

/// Commands with equal paths keep their context order under the stable sort.
///
/// Two commands share the root path, so path order cannot separate them. The
/// report must follow the order the context declares, and reversing the context
/// must reverse the findings: a non-stable sort would put them in an arbitrary
/// order and this reverses visibly.
#[test]
fn equal_paths_keep_their_context_order() {
    let mut first = command(
        &["demo"],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    first.inputs.push(input_with("no-emoji", Some("bool"), &[]));
    let mut second = command(
        &["demo"],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    second
        .inputs
        .push(input_with("colour-policy", Some("bool"), &[]));

    let mut context = AgentContext::new("fixture");
    context.commands.push(first);
    context.commands.push(second);
    let forward = check_global_options(&context, PolicyMode::Deny, &PolicyInputs::default());

    context.commands.reverse();
    let backward = check_global_options(&context, PolicyMode::Deny, &PolicyInputs::default());

    assert_eq!(
        forward
            .results
            .iter()
            .map(|finding| finding.message.clone())
            .collect::<Vec<_>>(),
        vec![
            "command `demo` declares `--no-emoji`, a near miss for the emoji option; use `--emoji auto|always|never`".to_owned(),
            "command `demo` declares `--colour-policy`, a near miss for the colour option; use `--color auto|always|never`".to_owned(),
        ],
        "equal paths keep the order the context declares"
    );
    assert_eq!(
        forward
            .results
            .iter()
            .map(|finding| finding.message.clone())
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>(),
        backward
            .results
            .iter()
            .map(|finding| finding.message.clone())
            .collect::<Vec<_>>(),
        "reversing the context reverses findings at an equal path"
    );
}

/// The findings of one report match a `googletest` matcher elementwise.
///
/// This is the matcher form the developers' guide asks for: it names the whole
/// expected list, so an extra, missing, or reordered finding fails with the
/// list rather than with the first mismatched field.
#[test]
fn findings_match_a_googletest_matcher() {
    let mut cmd = command(
        &["demo"],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    cmd.inputs.push(input_with("no-emoji", Some("bool"), &[]));
    let report = check_global_options(
        &context_with(cmd),
        PolicyMode::Warn,
        &PolicyInputs::default(),
    );

    let codes: Vec<String> = report
        .results
        .iter()
        .map(|finding| finding.code.clone())
        .collect();
    assert_that!(codes, elements_are![eq("global_option_near_miss")]);
}

/// Findings follow command-path order, and equal paths keep context order.
#[test]
fn findings_follow_path_order_then_context_order() {
    let mut context = AgentContext::new("fixture");
    let mut zebra = command(
        &["zebra"],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    zebra.inputs.push(input_with("no-emoji", Some("bool"), &[]));
    zebra.inputs.push(input_with("colour-policy", None, &[]));
    let mut alpha = command(
        &["alpha"],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    alpha.inputs.push(input_with("silent", Some("bool"), &[]));
    context.commands.push(zebra);
    context.commands.push(alpha);

    let report = check_global_options(&context, PolicyMode::Warn, &PolicyInputs::default());
    let paths: Vec<&str> = report
        .results
        .iter()
        .map(|finding| {
            if finding.message.contains("`alpha`") {
                "alpha"
            } else if finding.message.contains("`zebra`") {
                "zebra"
            } else {
                "unexpected"
            }
        })
        .collect();

    assert_eq!(paths, ["alpha", "zebra", "zebra"]);
    let zebra_messages: Vec<&str> = report
        .results
        .iter()
        .skip(1)
        .map(|finding| finding.message.as_str())
        .collect();
    assert_eq!(
        zebra_messages
            .first()
            .map(|message| message.contains("--no-emoji")),
        Some(true),
        "the first zebra input keeps its context position"
    );
    assert_eq!(
        zebra_messages
            .get(1)
            .map(|message| message.contains("--colour-policy")),
        Some(true),
        "the second zebra input follows it"
    );
}

#[test]
fn report_summary_and_vocabulary_are_consistent() {
    let mut cmd = command(
        &["demo"],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    cmd.inputs.push(input_with("no-emoji", Some("bool"), &[]));
    cmd.inputs.push(input_with("progress", Some("bool"), &[]));
    let report = check_global_options(
        &context_with(cmd),
        PolicyMode::Warn,
        &PolicyInputs::default(),
    );

    assert_eq!(report.summary.total, 2);
    assert_eq!(report.summary.warn, 2);
    assert_eq!(report.summary.deny, 0);
    assert_eq!(report.summary.off, 0);
    assert_eq!(report.vocabulary, crate::policy::Vocabulary::canonical());
    assert!(
        report.exceptions.is_empty(),
        "rule groups report findings, not the configured exception list"
    );
}
