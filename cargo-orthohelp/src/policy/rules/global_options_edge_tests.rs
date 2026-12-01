//! Projection edges and report-shape tests for the global option rules.
//!
//! The exhaustive classifier cases live in [`super::global_options_tests`].
//! This module covers the parts of the rule group around the classifier: how an
//! input projects to a name, a place, and a declared form; how findings are
//! ordered; which exception shapes suppress one; and the serialized report.
//!
//! These are the cases where an implementation that classified correctly could
//! still be wrong, because the defect would be in the driver rather than in the
//! verdict.

use pretty_assertions::assert_eq;
use rstest::rstest;

use ortho_config::agent_context::PolicyException;
use ortho_config::{AgentContext, AgentInput, InteractionMode, MutationEffect};

use super::global_options::check_global_options;
use super::global_options_tests::{context_for, input_with};
use super::tests::{command, context_with};
use crate::policy::{PolicyMode, PolicySeverity};

/// One row of [`undeclared_shapes_are_silent`].
///
/// Grouped because six columns is one more than the repository allows a
/// function, and the row reads better as a named record than as positional
/// arguments.
struct ShapeCase {
    /// Spelling the input declares.
    spelling: &'static str,
    /// Declared value type, if any.
    value_type: Option<&'static str>,
    /// Declared enumerated values.
    values: &'static [&'static str],
    /// Whether the command is the root.
    is_root: bool,
    /// Findings the row expects.
    expected: usize,
    /// Why the row expects that count.
    rationale: &'static str,
}

/// Shapes the rules deliberately do not judge, and the ones they do.
#[rstest]
#[case::width_boolean(ShapeCase { spelling: "width", value_type: Some("bool"), values: &[], is_root: true, expected: 0, rationale: "boolean `--width` is a switch" })]
#[case::canonical_name(ShapeCase { spelling: "json", value_type: None, values: &[], is_root: true, expected: 0, rationale: "a canonical name is never a near miss" })]
#[case::superset(ShapeCase { spelling: "color", value_type: Some("string"), values: &["auto", "always", "never", "sometimes"], is_root: true, expected: 0, rationale: "a superset of accepted values is not compared" })]
#[case::root_without_values(ShapeCase { spelling: "output-format", value_type: None, values: &[], is_root: true, expected: 1, rationale: "a root spelling without values is reported" })]
#[case::canonical_with_values(ShapeCase { spelling: "color", value_type: Some("string"), values: &["Auto", "Always", "Never"], is_root: true, expected: 0, rationale: "the canonical name with accepted values passes" })]
#[case::nested_single_word(ShapeCase { spelling: "silent", value_type: Some("bool"), values: &[], is_root: false, expected: 0, rationale: "a nested single-word boolean is not evidence" })]
#[case::nested_compound(ShapeCase { spelling: "no-emoji", value_type: Some("bool"), values: &[], is_root: false, expected: 1, rationale: "a nested compound boolean is evidence" })]
#[case::nested_accessible(ShapeCase { spelling: "accessible", value_type: Some("bool"), values: &[], is_root: false, expected: 1, rationale: "nested boolean `--accessible` is evidence" })]
#[case::nested_json(ShapeCase { spelling: "output-format", value_type: Some("string"), values: &["json", "yaml"], is_root: false, expected: 1, rationale: "declared `json` is evidence" })]
#[case::nested_boolean_structured(ShapeCase { spelling: "output-format", value_type: Some("bool"), values: &[], is_root: false, expected: 1, rationale: "boolean structured output is evidence" })]
#[case::nested_full_set(ShapeCase { spelling: "colour", value_type: Some("string"), values: &["auto", "always", "never"], is_root: false, expected: 1, rationale: "every identifying value is evidence" })]
#[case::nested_partial_set(ShapeCase { spelling: "colour", value_type: Some("string"), values: &["auto", "always"], is_root: false, expected: 0, rationale: "a partial identifying set is not evidence" })]
#[case::no_near_miss(ShapeCase { spelling: "verbose", value_type: Some("bool"), values: &[], is_root: true, expected: 0, rationale: "a concept with no near miss is never reported" })]
fn undeclared_shapes_are_silent(#[case] row: ShapeCase) {
    let values: Vec<String> = row.values.iter().map(|value| (*value).to_owned()).collect();
    let context = context_for(row.spelling, row.is_root, row.value_type, &values);
    let report = check_global_options(&context, PolicyMode::Deny);

    assert_eq!(
        report.results.len(),
        row.expected,
        "`--{}` ({}) should yield {} finding(s), got {:#?}",
        row.spelling,
        row.rationale,
        row.expected,
        report.results
    );
}

/// One row of [`projection_edges`], grouped for the same reason as [`ShapeCase`].
struct ProjectionCase {
    /// Declared long name, if any.
    long: Option<&'static str>,
    /// Declared value type, if any.
    value_type: Option<&'static str>,
    /// Declared enumerated values.
    values: &'static [&'static str],
    /// Whether the command is the root.
    is_root: bool,
    /// Findings the row expects.
    expected: usize,
    /// Why the row expects that count.
    rationale: &'static str,
}

/// Projection edges: how a name, a type, and a value list reach the rule.
#[rstest]
#[case::dashed_name(ProjectionCase { long: Some("--no-emoji"), value_type: None, values: &[], is_root: true, expected: 1, rationale: "a dashed long name normalizes" })]
#[case::many_dashes(ProjectionCase { long: Some("---no-emoji"), value_type: None, values: &[], is_root: true, expected: 1, rationale: "every leading dash is stripped" })]
#[case::dashes_only(ProjectionCase { long: Some("--"), value_type: None, values: &[], is_root: true, expected: 0, rationale: "a dashes-only name has no verdict" })]
#[case::empty_name(ProjectionCase { long: Some(""), value_type: None, values: &[], is_root: true, expected: 0, rationale: "an empty long name has no verdict" })]
#[case::no_long(ProjectionCase { long: None, value_type: None, values: &[], is_root: true, expected: 0, rationale: "an input without a long name has no verdict" })]
#[case::case_sensitive(ProjectionCase { long: Some("Emoji"), value_type: None, values: &[], is_root: true, expected: 0, rationale: "names compare case-sensitively" })]
#[case::near_neighbour(ProjectionCase { long: Some("no-emojis"), value_type: None, values: &[], is_root: true, expected: 0, rationale: "the table is closed to near neighbours" })]
#[case::underscore(ProjectionCase { long: Some("colour_policy"), value_type: None, values: &[], is_root: true, expected: 0, rationale: "kebab spelling is required" })]
#[case::root_boolean(ProjectionCase { long: Some("--color"), value_type: Some("bool"), values: &[], is_root: true, expected: 1, rationale: "root boolean `--color` is reported" })]
#[case::boolean_wins(ProjectionCase { long: Some("--color"), value_type: Some("bool"), values: &["auto"], is_root: true, expected: 1, rationale: "boolean wins over recorded values" })]
#[case::enum_without_values(ProjectionCase { long: Some("--output-format"), value_type: Some("string"), values: &[], is_root: true, expected: 1, rationale: "`enum` without values is not enumerated" })]
#[case::list_with_values(ProjectionCase { long: Some("--output-format"), value_type: Some("list"), values: &["json"], is_root: false, expected: 1, rationale: "a list type with values is enumerated" })]
#[case::folded_case(ProjectionCase { long: Some("--output-format"), value_type: Some("string"), values: &["JSON"], is_root: false, expected: 1, rationale: "values fold ASCII case" })]
#[case::non_ascii_case(ProjectionCase { long: Some("--output-format"), value_type: Some("string"), values: &["Jsön"], is_root: false, expected: 0, rationale: "non-ASCII case is not folded" })]
fn projection_edges(#[case] row: ProjectionCase) {
    let path: &[&str] = if row.is_root {
        &["demo"]
    } else {
        &["demo", "sub"]
    };
    let mut cmd = command(
        path,
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    cmd.inputs.push(AgentInput {
        name: "field".to_owned(),
        long: row.long.map(str::to_owned),
        value_type: row.value_type.map(str::to_owned),
        required: false,
        default: None,
        enum_values: row.values.iter().map(|value| (*value).to_owned()).collect(),
    });
    let report = check_global_options(&context_with(cmd), PolicyMode::Deny);

    assert_eq!(
        report.results.len(),
        row.expected,
        "{}: got {:#?}",
        row.rationale,
        report.results
    );
}

/// An empty command path is nested, so a bare spelling needs evidence.
#[test]
fn empty_path_is_nested() {
    let mut cmd = command(
        &[],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    cmd.inputs.push(input_with("no-emoji", Some("bool"), &[]));
    let report = check_global_options(&context_with(cmd), PolicyMode::Deny);

    assert_eq!(
        report.results.len(),
        1,
        "an empty path is not the root, but a compound boolean is still evidence"
    );
    let message = report
        .results
        .first()
        .map(|finding| finding.message.clone())
        .unwrap_or_default();
    assert!(
        message.starts_with("command `` declares"),
        "an empty path renders as an empty join: {message}"
    );
}

/// A context rooted at a wrapper command gives every real option two segments.
///
/// This is the documented limit for a Cargo-style `cargo demo` shape: root-only
/// checks see nothing at that depth, and the pinned row records it.
#[test]
fn wrapper_rooted_context_is_nested_throughout() {
    let mut cmd = command(
        &["cargo", "demo"],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    cmd.inputs.push(input_with("colour-policy", None, &[]));
    let report = check_global_options(&context_with(cmd), PolicyMode::Deny);

    assert!(
        report.results.is_empty(),
        "a two-segment wrapper path is nested, so a bare spelling needs evidence"
    );
}

/// Every glossary spelling is reported on the root, whatever its form.
#[test]
fn root_reports_every_glossary_spelling() {
    let mut cmd = command(
        &["demo"],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    for spelling in [
        "output-format",
        "diag-json",
        "json-output",
        "text",
        "plain-output",
        "colour",
        "colour-policy",
        "color-policy",
        "no-emoji",
        "emoji-policy",
        "progress-policy",
        "accessible",
        "accessibility-mode",
        "no-paging",
        "disable-pager",
        "columns",
        "terminal-width",
        "lang",
        "language",
        "silent",
    ] {
        cmd.inputs.push(input_with(spelling, None, &[]));
    }
    let report = check_global_options(&context_with(cmd), PolicyMode::Warn);

    assert_eq!(
        report.results.len(),
        20,
        "all twenty near-miss spellings should be reported on the root"
    );
    assert!(
        report
            .results
            .iter()
            .all(|finding| finding.code == "global_option_near_miss"),
        "every root finding is a near miss: {:#?}",
        report.results
    );
}

/// Adding a declared value can change one verdict and must not disturb another.
///
/// This pins the shape that a Windows property run found: appending a foreign
/// value to an input declared with no values turns `Other` into `Enumerated`,
/// which is counter-evidence for structured output. The finding for that input
/// disappears while its neighbour's finding is unchanged, so a comparison that
/// lines the two reports up by position misattributes one message to the other.
#[test]
fn a_value_change_shifts_findings_without_altering_their_text() {
    let mut cmd = command(
        &["demo"],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    cmd.inputs
        .push(input_with("output-format", Some("string"), &[]));
    cmd.inputs.push(input_with("silent", Some("string"), &[]));
    let before = check_global_options(&context_with(cmd.clone()), PolicyMode::Deny);

    cmd.inputs
        .first_mut()
        .expect("the control declares one input")
        .enum_values
        .push("foreign".to_owned());
    let after = check_global_options(&context_with(cmd), PolicyMode::Deny);

    assert_eq!(
        before.results.len(),
        2,
        "both spellings are near misses while neither declares values"
    );
    assert_eq!(
        after.results.len(),
        1,
        "declaring a non-JSON value rules structured output out"
    );
    assert_eq!(
        after.results.first().map(|finding| finding.message.clone()),
        before.results.get(1).map(|finding| finding.message.clone()),
        "the surviving finding keeps the neighbour's text, at a new position"
    );
}

/// Off mode reports nothing at all, whatever the context declares.
#[test]
fn off_mode_reports_nothing() {
    let mut cmd = command(
        &["demo"],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    cmd.inputs.push(input_with("no-emoji", Some("bool"), &[]));
    let report = check_global_options(&context_with(cmd), PolicyMode::Off);

    assert_eq!(report.results.len(), 0, "off mode must report nothing");
    assert_eq!(report.summary.total, 0);
    assert_eq!(report.mode, PolicyMode::Off);
}

/// The mode argument decides severity, not the context's own policy mode.
#[rstest]
#[case(PolicyMode::Warn, PolicySeverity::Warn)]
#[case(PolicyMode::Deny, PolicySeverity::Deny)]
fn severity_follows_the_mode_argument(#[case] mode: PolicyMode, #[case] severity: PolicySeverity) {
    let mut context = context_with({
        let mut cmd = command(
            &["demo"],
            InteractionMode::NonInteractive,
            MutationEffect::ReadOnly,
        );
        cmd.inputs.push(input_with("no-emoji", Some("bool"), &[]));
        cmd
    });
    context.policy.agent_native = ortho_config::agent_context::PolicyMode::Off;

    let report = check_global_options(&context, mode);

    assert_eq!(report.results.len(), 1);
    assert_eq!(
        report.results.first().map(|finding| finding.severity),
        Some(severity)
    );
}

/// The summary counts the findings, the vocabulary is canonical, and no
/// exception is advertised.
#[test]
fn report_summary_and_vocabulary_are_consistent() {
    let mut cmd = command(
        &["demo"],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    cmd.inputs.push(input_with("no-emoji", Some("bool"), &[]));
    cmd.inputs.push(input_with("progress", Some("bool"), &[]));
    let report = check_global_options(&context_with(cmd), PolicyMode::Warn);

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

/// A `flag` exception suppresses the finding it names, on its own scope only.
#[test]
fn scoped_flag_exception_suppresses_only_its_command() {
    let mut context = AgentContext::new("fixture");
    for path in [&["demo", "build"][..], &["demo", "render"][..]] {
        let mut cmd = command(
            path,
            InteractionMode::NonInteractive,
            MutationEffect::ReadOnly,
        );
        cmd.inputs.push(input_with("no-emoji", Some("bool"), &[]));
        context.commands.push(cmd);
    }
    context.policy.exceptions.push(PolicyException {
        kind: "flag".to_owned(),
        name: "--no-emoji".to_owned(),
        command_path: Some("demo build".to_owned()),
    });

    let report = check_global_options(&context, PolicyMode::Deny);

    assert_eq!(report.results.len(), 1, "only `demo render` should remain");
    let message = report
        .results
        .first()
        .map(|finding| finding.message.clone())
        .unwrap_or_default();
    assert!(
        message.contains("demo render"),
        "the surviving finding names the other command: {message}"
    );
}

/// An exception kind other than `flag`, or an unknown one, suppresses nothing.
#[rstest]
#[case("verb")]
#[case("subcommand")]
fn non_flag_exception_suppresses_nothing(#[case] kind: &str) {
    let mut context = context_with({
        let mut cmd = command(
            &["demo"],
            InteractionMode::NonInteractive,
            MutationEffect::ReadOnly,
        );
        cmd.inputs.push(input_with("no-emoji", Some("bool"), &[]));
        cmd
    });
    context.policy.exceptions.push(PolicyException {
        kind: kind.to_owned(),
        name: "--no-emoji".to_owned(),
        command_path: None,
    });

    let report = check_global_options(&context, PolicyMode::Deny);

    assert_eq!(
        report.results.len(),
        1,
        "a `{kind}` exception covers no flag"
    );
}
