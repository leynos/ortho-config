//! Exhaustive and named tests for the global option glossary rules.
//!
//! Two layers of evidence live here. [`quotient_cases_are_exhaustive_state_space`]
//! enumerates every name the table declares together with representative names
//! it does not, both places, and all 127 non-empty subsets of a small value
//! vocabulary. It compares the report against a literal oracle that repeats the
//! spellings rather than reading the table, so a rule that agrees with a
//! reworded table still fails.
//!
//! The named tables below pin the cases the roadmap bullet lists, the shapes the
//! rules deliberately do not judge, the projection edges, and the report's
//! ordering, severity, exception, and summary contract.

use pretty_assertions::assert_eq;

use ortho_config::{AgentContext, AgentInput, InteractionMode, MutationEffect};

use super::global_options::check_global_options;
use super::tests::{command, context_with};
use crate::policy::{PolicyInputs, PolicyMode, PolicyReport};

/// The values the exhaustive enumeration permutes.
///
/// Four are accepted values from the table and three are foreign, so a subset
/// can name every identifying value of a concept, some of them, or none.
const VALUES: [&str; 7] = ["auto", "always", "never", "on", "off", "json", "foreign"];

/// Names the table does not declare, used to show the rule is closed.
const NEUTRAL_NAMES: [&str; 4] = ["target", "output", "format", "host"];

/// The declared form the oracle is asked about.
///
/// Spelled out rather than inferred from an option, because an empty value list
/// and an `Other` declaration are different facts: only the former is a
/// (vacuous) enumeration, and only an enumeration can be counter-evidence.
#[derive(Debug, Clone, Copy)]
pub(super) enum OracleForm<'a> {
    /// Declared as a boolean.
    Boolean,
    /// Declared with these enumerated values.
    Enumerated(&'a [String]),
    /// Declared with neither.
    Other,
}

/// The near-miss spellings the oracle restates, with their concept and usage.
///
/// Deliberately a literal list, not a read of `GLOBAL_OPTION_CONCEPTS`: an
/// oracle that shared the table could agree with a table mistake.
const NEAR_MISSES: [(&str, &str, &str); 15] = [
    ("output-format", "structured-output", "--json"),
    ("diag-json", "structured-output", "--json"),
    ("json-output", "structured-output", "--json"),
    ("text", "plain-output", "--plain"),
    ("plain-output", "plain-output", "--plain"),
    ("colour", "colour", "--color auto|always|never"),
    ("colour-policy", "colour", "--color auto|always|never"),
    ("color-policy", "colour", "--color auto|always|never"),
    ("no-emoji", "emoji", "--emoji auto|always|never"),
    ("emoji-policy", "emoji", "--emoji auto|always|never"),
    (
        "progress-policy",
        "progress",
        "--progress auto|always|never",
    ),
    ("accessible", "accessibility", "--accessibility auto|on|off"),
    (
        "accessibility-mode",
        "accessibility",
        "--accessibility auto|on|off",
    ),
    ("no-paging", "pager", "--no-pager"),
    ("disable-pager", "pager", "--no-pager"),
];

/// The remaining near-miss spellings, whose concepts are switches or free values.
const MORE_NEAR_MISSES: [(&str, &str, &str); 5] = [
    ("columns", "width", "--width <columns>"),
    ("terminal-width", "width", "--width <columns>"),
    ("lang", "locale", "--locale <locale>"),
    ("language", "locale", "--locale <locale>"),
    ("silent", "quiet", "--quiet"),
];

/// The policy canonicals the oracle restates, with their accepted values.
const CANONICALS: [(&str, &[&str]); 4] = [
    ("color", &["auto", "always", "never"]),
    ("emoji", &["auto", "always", "never"]),
    ("progress", &["auto", "always", "never"]),
    ("accessibility", &["auto", "on", "off"]),
];

/// One near-miss spelling the oracle restates.
#[derive(Debug, Clone, Copy)]
struct NearMiss {
    /// The spelling itself, without dashes.
    spelling: &'static str,
    /// Concept the spelling belongs to.
    concept: &'static str,
}

/// Builds the report a case expects, as a literal.
pub(super) fn expected_results(name: &str, is_root: bool, form: OracleForm<'_>) -> Vec<String> {
    if let Some((canonical, _)) = CANONICALS.iter().find(|(canonical, _)| *canonical == name) {
        let judged = matches!(form, OracleForm::Boolean) && (is_root || *canonical == "progress");
        return if judged {
            vec![format!("global_option_value:--{canonical}")]
        } else {
            Vec::new()
        };
    }
    if let Some((spelling, concept, _)) = NEAR_MISSES
        .iter()
        .chain(MORE_NEAR_MISSES.iter())
        .find(|(spelling, _, _)| *spelling == name)
    {
        let row = NearMiss { spelling, concept };
        return near_miss_result(&row, is_root, form);
    }
    Vec::new()
}

/// Returns the oracle's verdict for one near-miss spelling.
fn near_miss_result(row: &NearMiss, is_root: bool, form: OracleForm<'_>) -> Vec<String> {
    if rules_out_structured_output(row, form) {
        return Vec::new();
    }
    if is_root || has_evidence(row, form) {
        vec![format!("global_option_near_miss:--{}", row.spelling)]
    } else {
        Vec::new()
    }
}

/// Returns whether a declaration rules the structured-output concept out.
///
/// Only an enumerated declaration can: `Other` and a boolean declaration say
/// nothing about the value set. Split out so the verdict's condition reads as
/// one clause rather than three.
fn rules_out_structured_output(row: &NearMiss, form: OracleForm<'_>) -> bool {
    matches!(form, OracleForm::Enumerated(values) if row.concept == "structured-output" && !values.iter().any(|value| value.eq_ignore_ascii_case("json")))
}

/// Returns whether the declaration is positive evidence for its concept.
fn has_evidence(row: &NearMiss, form: OracleForm<'_>) -> bool {
    match form {
        OracleForm::Boolean => !takes_free_value(row) && is_compound(row),
        OracleForm::Enumerated(values) => identifies(row, values),
        OracleForm::Other => false,
    }
}

/// Returns whether the row's concept takes a free value.
///
/// The four free-value spellings are the only near misses whose concept has a
/// placeholder: width renders `<columns>` and locale renders `<locale>`.
fn takes_free_value(row: &NearMiss) -> bool {
    matches!(
        row.spelling,
        "columns" | "terminal-width" | "lang" | "language"
    )
}

/// Returns whether the row's spelling is compound, or is the name §5 calls out.
fn is_compound(row: &NearMiss) -> bool {
    row.spelling.contains('-') || row.spelling == "accessible"
}

/// Returns whether declared values contain every identifying value.
fn identifies(row: &NearMiss, values: &[String]) -> bool {
    let has_value = |wanted: &str| {
        values
            .iter()
            .any(|value| value.eq_ignore_ascii_case(wanted))
    };
    let all_of = |wanted: &[&str]| wanted.iter().all(|value| has_value(value));
    match row.concept {
        "structured-output" => has_value("json"),
        "colour" | "emoji" | "progress" => all_of(&["auto", "always", "never"]),
        "accessibility" => all_of(&["auto", "on", "off"]),
        _ => false,
    }
}

/// Builds a named input carrying the supplied declaration.
pub(super) fn input_with(name: &str, value_type: Option<&str>, values: &[String]) -> AgentInput {
    AgentInput {
        name: name.replace('-', "_"),
        long: Some(name.to_owned()),
        value_type: value_type.map(str::to_owned),
        required: false,
        default: None,
        enum_values: values.to_vec(),
        positional: None,
        value_name: None,
        short: None,
        last: false,
    }
}

/// Builds a one-input context at the supplied place.
pub(super) fn context_for(
    name: &str,
    is_root: bool,
    value_type: Option<&str>,
    values: &[String],
) -> AgentContext {
    let path: &[&str] = if is_root { &["demo"] } else { &["demo", "sub"] };
    let mut command = command(
        path,
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    );
    command.inputs.push(input_with(name, value_type, values));
    context_with(command)
}

/// Returns the report's findings as `code:argument` strings, in order.
pub(super) fn observed(report: &PolicyReport) -> Vec<String> {
    report
        .results
        .iter()
        .map(|finding| {
            let bare = finding
                .message
                .split("declares `--")
                .nth(1)
                .and_then(|rest| rest.split('`').next())
                .unwrap_or("");
            if bare.is_empty() {
                finding.code.clone()
            } else {
                format!("{}:--{bare}", finding.code)
            }
        })
        .collect()
}

/// Counts accumulated while the exhaustive enumeration runs.
#[derive(Debug, Default, Clone, Copy)]
struct Totals {
    /// Classifier cases compared.
    cases: usize,
    /// Near-miss findings the oracle predicted.
    near_misses: usize,
    /// Of those, the ones the oracle predicted on the root command.
    root_near_misses: usize,
    /// Boolean-policy findings the oracle predicted.
    boolean_policies: usize,
}

impl Totals {
    /// Adds one compared case and its expected findings.
    fn record(&mut self, expected: &[String], is_root: bool) {
        self.cases += 1;
        let near = expected
            .iter()
            .filter(|finding| finding.starts_with("global_option_near_miss"))
            .count();
        self.near_misses += near;
        if is_root {
            self.root_near_misses += near;
        }
        self.boolean_policies += expected
            .iter()
            .filter(|finding| finding.starts_with("global_option_value"))
            .count();
    }
}

/// Every name the table declares, then four it does not.
fn enumerated_names() -> Vec<String> {
    let near_misses = [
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
    ];
    let canonicals = [
        "json",
        "plain",
        "color",
        "emoji",
        "progress",
        "accessibility",
        "no-pager",
        "width",
        "locale",
        "quiet",
        "verbose",
    ];
    near_misses
        .iter()
        .chain(canonicals.iter())
        .chain(NEUTRAL_NAMES.iter())
        .map(|name| (*name).to_owned())
        .collect()
}

/// Compares one name and place across every declared form the model names.
fn compare_every_declared_form(name: &str, is_root: bool, totals: &mut Totals) {
    for mask in 1_u32..(1 << VALUES.len()) {
        let values: Vec<String> = VALUES
            .iter()
            .enumerate()
            .filter(|(bit, _)| mask & (1 << bit) != 0)
            .map(|(_, value)| (*value).to_owned())
            .collect();
        let context = context_for(name, is_root, Some("string"), &values);
        let report = check_global_options(&context, PolicyMode::Deny, &PolicyInputs::default());
        let expected = expected_results(name, is_root, OracleForm::Enumerated(&values));
        assert_eq!(
            observed(&report),
            expected,
            "name `{name}`, root `{is_root}`, values {values:?}"
        );
        totals.record(&expected, is_root);
    }
    // `Other`: declared with neither a boolean type nor values.
    let other = context_for(name, is_root, Some("string"), &[]);
    let other_report = check_global_options(&other, PolicyMode::Deny, &PolicyInputs::default());
    let other_expected = expected_results(name, is_root, OracleForm::Other);
    assert_eq!(
        observed(&other_report),
        other_expected,
        "name `{name}`, root `{is_root}`, other"
    );
    totals.record(&other_expected, is_root);

    let boolean = context_for(name, is_root, Some("bool"), &[]);
    let boolean_report = check_global_options(&boolean, PolicyMode::Deny, &PolicyInputs::default());
    let boolean_expected = expected_results(name, is_root, OracleForm::Boolean);
    assert_eq!(
        observed(&boolean_report),
        boolean_expected,
        "name `{name}`, root `{is_root}`, boolean"
    );
    totals.record(&boolean_expected, is_root);
}

/// Every name, both places, and every declared form agree with the literal
/// oracle, and the totals are pinned.
///
/// The table declares 20 near-miss spellings and 11 canonical names, so 31
/// names are enumerated; 4 neutral names join them. The declared forms are
/// `Boolean`, `Other`, and every non-empty subset of seven values, which is 129
/// forms, so 35 names times 2 places times 129 forms is 9,030 cases. A table
/// change moves a total and fails here rather than silently rewriting the
/// expectations.
#[test]
fn quotient_cases_are_exhaustive_state_space() {
    let mut totals = Totals::default();
    for name in enumerated_names() {
        for is_root in [true, false] {
            compare_every_declared_form(&name, is_root, &mut totals);
        }
    }
    assert_eq!(
        totals.cases, 9_030,
        "the enumerated states changed size: 35 names x 2 places x 129 declarations"
    );
    assert_eq!(
        totals.near_misses, 2_724,
        "the near-miss total changed; re-derive it before editing this figure"
    );
    assert_eq!(
        totals.root_near_misses, 2_391,
        "the root near-miss total changed; re-derive it before editing this figure"
    );
    assert_eq!(
        totals.near_misses - totals.root_near_misses,
        333,
        "the nested near-miss total changed; re-derive it before editing this figure"
    );
    assert_eq!(
        totals.boolean_policies, 5,
        "exactly five name/place pairs are boolean policy findings"
    );
}
