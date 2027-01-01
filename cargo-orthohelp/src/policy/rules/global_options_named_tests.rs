//! Named tables for the global option rules.
//!
//! These are the cases the roadmap bullet, the users' guide, and the design
//! document name in prose, pinned one row each. The exhaustive classifier cases
//! live in [`super::global_options_tests`]; this module holds the readable
//! half, so a reviewer can check one specific promise without reading the
//! enumeration.

use pretty_assertions::assert_eq;
use rstest::rstest;

use ortho_config::{InteractionMode, MutationEffect};

use super::global_options::check_global_options;
use super::global_options_tests::input_with;
use super::tests::{command, context_with};
use crate::policy::{PolicyInputs, PolicyMode, PolicySeverity};

/// Each spelling the roadmap bullet names is reported on the root, with the
/// message the decision log fixes.
#[rstest]
#[case(
    "output-format",
    "command `demo` declares `--output-format`, a near miss for the structured-output option; expose `--json` (other `--output-format` values may remain if declared)"
)]
#[case(
    "colour-policy",
    "command `demo` declares `--colour-policy`, a near miss for the colour option; use `--color auto|always|never`"
)]
#[case(
    "diag-json",
    "command `demo` declares `--diag-json`, a near miss for the structured-output option; expose `--json` (other `--diag-json` values may remain if declared)"
)]
#[case(
    "no-emoji",
    "command `demo` declares `--no-emoji`, a near miss for the emoji option; use `--emoji auto|always|never`"
)]
#[case(
    "accessible",
    "command `demo` declares `--accessible`, a near miss for the accessibility option; use `--accessibility auto|on|off`"
)]
fn roadmap_spellings(#[case] spelling: &str, #[case] expected_message: &str) {
    let mut cmd = command(
        &["demo"],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    cmd.inputs.push(input_with(spelling, None, &[]));
    let report = check_global_options(
        &context_with(cmd),
        PolicyMode::Warn,
        &PolicyInputs::default(),
    );

    let finding = report
        .results
        .first()
        .unwrap_or_else(|| panic!("`{spelling}` should be reported on the root"));
    assert_eq!(finding.message, expected_message);
    assert_eq!(finding.code, "global_option_near_miss");
    assert_eq!(finding.rule_id, "agent-native.global-options.near-miss");
    assert_eq!(finding.severity, PolicySeverity::Warn);
    assert_eq!(finding.location, None);
}

/// Boolean `--progress` is the finding the roadmap names, on any command.
#[rstest]
#[case(&["demo"], 1)]
#[case(&["demo", "build"], 1)]
fn boolean_progress_is_reported_in_both_places(#[case] path: &[&str], #[case] expected: usize) {
    let mut cmd = command(
        path,
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    cmd.inputs.push(input_with("progress", Some("bool"), &[]));
    let report = check_global_options(
        &context_with(cmd),
        PolicyMode::Deny,
        &PolicyInputs::default(),
    );

    assert_eq!(
        report.results.len(),
        expected,
        "boolean `--progress` is a near miss on every command"
    );
    assert_eq!(
        report
            .results
            .first()
            .map(|finding| finding.message.clone()),
        Some(format!(
            "command `{}` declares `--progress` as a boolean; use `--progress auto|always|never`",
            path.join(" ")
        ))
    );
}

/// Every noun in the roadmap bullet resolves to a concept that lints it.
///
/// The `verbose` row is the deliberate exception: the concept exists, its
/// canonical name is `--verbose`, and it has no near miss, because the roadmap
/// lists it as a name to standardize rather than as a spelling to reject.
#[rstest]
#[case("colour", "--color", true)]
#[case("emoji", "--emoji", true)]
#[case("progress", "--progress", true)]
#[case("accessibility", "--accessibility", true)]
#[case("plain output", "--plain", true)]
#[case("pager control", "--no-pager", true)]
#[case("width", "--width", true)]
#[case("locale", "--locale", true)]
#[case("quiet", "--quiet", true)]
#[case("verbose", "--verbose", false)]
fn every_roadmap_concept_is_covered(
    #[case] noun: &str,
    #[case] canonical: &str,
    #[case] has_near_miss: bool,
) {
    let concept = crate::policy::vocabulary::global_options::concept_for_long_name(canonical)
        .unwrap_or_else(|| panic!("roadmap noun `{noun}` should resolve to `{canonical}`"));

    assert_eq!(concept.canonical, canonical);
    assert_eq!(
        !concept.near_misses.is_empty(),
        has_near_miss,
        "concept `{noun}` near-miss presence changed"
    );
}

/// A domain command's own glossary spelling is not judged.
///
/// This is the users' guide's promise: a domain command with its own `--color`
/// is not held to the global glossary. Each row uses a declaration that
/// carries no evidence for the concept.
#[rstest]
#[case("paint", "colour", Some("enum(red, green)"))]
#[case("print", "color", Some("bool"))]
#[case("plot", "colour", Some("bool"))]
#[case("search", "text", Some("bool"))]
#[case("export", "columns", None)]
#[case("convert", "output-format", Some("enum(png, webp)"))]
#[case("render", "colour", None)]
fn nested_domain_options_are_silent(
    #[case] verb: &str,
    #[case] spelling: &str,
    #[case] value_type: Option<&str>,
) {
    let values = match value_type {
        Some("enum(red, green)") => vec!["red".to_owned(), "green".to_owned()],
        Some("enum(png, webp)") => vec!["png".to_owned(), "webp".to_owned()],
        _ => Vec::new(),
    };
    // The case table names an `enum(...)` type because that is how the guide
    // describes the option; the projection records `string` with values.
    let declared = value_type.map(|declaration| {
        if declaration.starts_with("enum(") {
            "string"
        } else {
            declaration
        }
    });
    let mut cmd = command(
        &["demo", verb],
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    cmd.inputs.push(input_with(spelling, declared, &values));
    let report = check_global_options(
        &context_with(cmd),
        PolicyMode::Deny,
        &PolicyInputs::default(),
    );

    assert!(
        report.results.is_empty(),
        "`{verb} --{spelling}` must not be judged, got {:#?}",
        report.results
    );
}
