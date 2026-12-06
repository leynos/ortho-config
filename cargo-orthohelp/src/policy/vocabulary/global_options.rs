//! Canonical human-facing global option glossary.
//!
//! `docs/agent-native-cli-design.md` §5 names the concepts every agent-native
//! CLI should express with one long option, the values that option accepts,
//! and the legacy spellings that mean the same thing. This module is the
//! shared data contract: the skill validator (6.3.2) reads it, and the
//! agent-context rule group (`policy::rules::global_options`, roadmap 7.1.3)
//! reads the same table, so the two consumers cannot disagree about the
//! glossary.
//!
//! Lint *scoping* — where a spelling is judged, and what declared evidence a
//! nested command must supply — deliberately lives in the rule module, not
//! here. The skill validator's behaviour depends on this table, so a change of
//! policy scope must not reach it by editing shared data.
//!
//! The [`Vocabulary`] wire struct is deliberately not extended. Adding a
//! field would change the policy-report schema, and the glossary is a
//! build-time lookup rather than something a consumer needs on the wire.
//!
//! [`Vocabulary`]: crate::policy::Vocabulary

/// One canonical global option concept from design §5.
///
/// The type is `#[non_exhaustive]` because the table is a build-time constant
/// that later work extends; a consumer reads these fields and never builds a
/// row of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct GlobalOptionConcept {
    /// Stable concept identifier, for example `colour`.
    pub concept: &'static str,
    /// Canonical long option name including the leading `--`.
    pub canonical: &'static str,
    /// Closed policy values the canonical option accepts.
    ///
    /// Empty when the concept is a switch or takes a free value. A free value
    /// is described by [`GlobalOptionConcept::placeholder`] instead, because
    /// listing one would claim the option rejects everything else.
    pub accepted_values: &'static [&'static str],
    /// Placeholder for a free value, written without angle brackets.
    ///
    /// `None` for a concept with closed values and for a switch. This is what
    /// distinguishes `--width <columns>` from boolean `--quiet` in a usage
    /// hint, since both have an empty `accepted_values`.
    pub placeholder: Option<&'static str>,
    /// Legacy or malformed spellings that mean this concept.
    pub near_misses: &'static [&'static str],
}

/// The canonical global option concepts from design §5.
///
/// A project may omit a concept it does not support; omission is not a
/// finding. A concept that is present must use the canonical name and, where
/// listed, one of the accepted values.
pub const GLOBAL_OPTION_CONCEPTS: &[GlobalOptionConcept] = &[
    GlobalOptionConcept {
        concept: "structured-output",
        canonical: "--json",
        accepted_values: &[],
        placeholder: None,
        near_misses: &["--output-format", "--diag-json", "--json-output"],
    },
    GlobalOptionConcept {
        concept: "plain-output",
        canonical: "--plain",
        accepted_values: &[],
        placeholder: None,
        near_misses: &["--text", "--plain-output"],
    },
    GlobalOptionConcept {
        concept: "colour",
        canonical: "--color",
        accepted_values: &["auto", "always", "never"],
        placeholder: None,
        near_misses: &["--colour", "--colour-policy", "--color-policy"],
    },
    GlobalOptionConcept {
        concept: "emoji",
        canonical: "--emoji",
        accepted_values: &["auto", "always", "never"],
        placeholder: None,
        near_misses: &["--no-emoji", "--emoji-policy"],
    },
    GlobalOptionConcept {
        concept: "progress",
        canonical: "--progress",
        accepted_values: &["auto", "always", "never"],
        placeholder: None,
        near_misses: &["--progress-policy"],
    },
    GlobalOptionConcept {
        concept: "accessibility",
        canonical: "--accessibility",
        accepted_values: &["auto", "on", "off"],
        placeholder: None,
        near_misses: &["--accessible", "--accessibility-mode"],
    },
    GlobalOptionConcept {
        concept: "pager",
        canonical: "--no-pager",
        accepted_values: &[],
        placeholder: None,
        near_misses: &["--no-paging", "--disable-pager"],
    },
    GlobalOptionConcept {
        concept: "width",
        canonical: "--width",
        accepted_values: &[],
        placeholder: Some("columns"),
        near_misses: &["--columns", "--terminal-width"],
    },
    GlobalOptionConcept {
        concept: "locale",
        canonical: "--locale",
        accepted_values: &[],
        placeholder: Some("locale"),
        near_misses: &["--lang", "--language"],
    },
    GlobalOptionConcept {
        concept: "quiet",
        canonical: "--quiet",
        accepted_values: &[],
        placeholder: None,
        near_misses: &["--silent"],
    },
    GlobalOptionConcept {
        concept: "verbose",
        canonical: "--verbose",
        accepted_values: &[],
        placeholder: None,
        near_misses: &[],
    },
];

/// The value-sensitive off-policy flags and their canonical replacement.
///
/// A bare `--format` or `--output` is a legitimate domain option — `--output`
/// usually names a destination path (clig.dev: "`-o`, `--output`: Output
/// file") — so only the `json` value is off policy. Design §5, §6.1, and the
/// gap analysis in `docs/ddlint-gap-analysis.md` all leave the other values to
/// the project; in particular no value selects `--plain`, which is a plain-text
/// fallback for when human formatting breaks machine use, not the advice a
/// `--format text` declaration should receive.
const VALUE_SENSITIVE_FLAGS: &[&str] = &["format", "output"];

/// The off-policy flag spellings whose replacement depends on no value.
const PLAIN_OFF_POLICY_FLAGS: &[(&str, &str)] = &[("--skip-confirmations", "--force")];

/// Off-policy command verbs from design §5 and their canonical replacement.
const OFF_POLICY_VERBS: &[(&str, &str)] = &[("info", "get"), ("ls", "list")];

/// Strips one optional leading `--` so a caller may pass either spelling.
fn bare_name(name: &str) -> &str {
    name.strip_prefix("--").unwrap_or(name)
}

/// Returns the concept whose canonical name matches `name`.
///
/// The comparison accepts the name with or without the leading `--`.
///
/// # Examples
///
/// ```rust
/// use cargo_orthohelp::policy::vocabulary::global_options::concept_for_long_name;
///
/// assert_eq!(concept_for_long_name("--color").map(|c| c.concept), Some("colour"));
/// assert!(concept_for_long_name("--format").is_none());
/// ```
#[must_use]
pub fn concept_for_long_name(name: &str) -> Option<&'static GlobalOptionConcept> {
    let wanted = bare_name(name);
    GLOBAL_OPTION_CONCEPTS
        .iter()
        .find(|concept| bare_name(concept.canonical) == wanted)
}

/// Returns the concept whose near-miss list contains `name`.
///
/// # Examples
///
/// ```rust
/// use cargo_orthohelp::policy::vocabulary::global_options::near_miss_concept;
///
/// assert_eq!(
///     near_miss_concept("--colour-policy").map(|c| c.canonical),
///     Some("--color")
/// );
/// assert!(near_miss_concept("--color").is_none());
/// ```
#[must_use]
pub fn near_miss_concept(name: &str) -> Option<&'static GlobalOptionConcept> {
    let wanted = bare_name(name);
    GLOBAL_OPTION_CONCEPTS.iter().find(|concept| {
        concept
            .near_misses
            .iter()
            .any(|near_miss| bare_name(near_miss) == wanted)
    })
}

/// Returns whether `value` is one of a concept's accepted values.
///
/// # Examples
///
/// ```rust
/// use cargo_orthohelp::policy::vocabulary::global_options::{
///     accepted_value, concept_for_long_name,
/// };
///
/// let colour = concept_for_long_name("--color").expect("colour concept");
/// assert!(accepted_value(colour, "always"));
/// assert!(!accepted_value(colour, "sometimes"));
/// ```
#[must_use]
pub fn accepted_value(concept: &GlobalOptionConcept, value: &str) -> bool {
    concept.accepted_values.contains(&value)
}

/// Returns the canonical replacement for an off-policy flag spelling.
///
/// `--format` and `--output` are value-sensitive: only the `json` value has a
/// canonical replacement, which is `--json`, and other values are left to
/// domain policy. The value comparison ignores ASCII case, because an author's
/// `enum(Json, Yaml)` declaration describes the same values as
/// `enum(json, yaml)` and clap kebab-cases enum variant names only for its own
/// generated possible values.
///
/// There is deliberately no advice for `--format text`: `--plain` is not the
/// same request, and no rule in this crate recommends it.
///
/// # Examples
///
/// ```rust
/// use cargo_orthohelp::policy::vocabulary::global_options::off_policy_flag_replacement;
///
/// assert_eq!(off_policy_flag_replacement("--format", Some("json")), Some("--json"));
/// assert_eq!(off_policy_flag_replacement("--format", Some("Json")), Some("--json"));
/// assert_eq!(off_policy_flag_replacement("--output", Some("JSON")), Some("--json"));
/// assert_eq!(off_policy_flag_replacement("--format", Some("text")), None);
/// assert_eq!(off_policy_flag_replacement("--format", Some("yaml")), None);
/// assert_eq!(
///     off_policy_flag_replacement("--skip-confirmations", None),
///     Some("--force")
/// );
/// ```
#[must_use]
pub fn off_policy_flag_replacement(name: &str, value: Option<&str>) -> Option<&'static str> {
    let wanted = bare_name(name);
    if let Some((_, replacement)) = PLAIN_OFF_POLICY_FLAGS
        .iter()
        .find(|(flag, _)| bare_name(flag) == wanted)
    {
        return Some(replacement);
    }
    if !VALUE_SENSITIVE_FLAGS.contains(&wanted) {
        return None;
    }
    value
        .filter(|declared| declared.eq_ignore_ascii_case("json"))
        .map(|_| "--json")
}

/// Returns the canonical replacement for an off-policy command verb.
///
/// # Examples
///
/// ```rust
/// use cargo_orthohelp::policy::vocabulary::global_options::off_policy_verb_replacement;
///
/// assert_eq!(off_policy_verb_replacement("info"), Some("get"));
/// assert_eq!(off_policy_verb_replacement("list"), None);
/// ```
#[must_use]
pub fn off_policy_verb_replacement(verb: &str) -> Option<&'static str> {
    OFF_POLICY_VERBS
        .iter()
        .find(|(candidate, _)| *candidate == verb)
        .map(|(_, replacement)| *replacement)
}

/// Builds the canonical usage text for a concept.
///
/// The text is what design §5 writes: the canonical spelling, followed by the
/// accepted values joined with `|` when the concept has a closed set, or by the
/// placeholder in angle brackets when it takes a free value. A switch has no
/// remainder at all.
///
/// The first whitespace-delimited token is always the canonical spelling,
/// which is the definition the policy report's `replacement` field relies on.
///
/// # Examples
///
/// ```rust
/// use cargo_orthohelp::policy::vocabulary::global_options::{
///     concept_for_long_name, replacement_hint,
/// };
///
/// let colour = concept_for_long_name("--color").expect("colour concept");
/// assert_eq!(replacement_hint(colour), "--color auto|always|never");
/// let width = concept_for_long_name("--width").expect("width concept");
/// assert_eq!(replacement_hint(width), "--width <columns>");
/// let quiet = concept_for_long_name("--quiet").expect("quiet concept");
/// assert_eq!(replacement_hint(quiet), "--quiet");
/// ```
#[must_use]
pub fn replacement_hint(concept: &GlobalOptionConcept) -> String {
    if !concept.accepted_values.is_empty() {
        format!(
            "{} {}",
            concept.canonical,
            concept.accepted_values.join("|")
        )
    } else if let Some(placeholder) = concept.placeholder {
        format!("{} <{placeholder}>", concept.canonical)
    } else {
        concept.canonical.to_owned()
    }
}

#[cfg(test)]
#[path = "global_options_doc_tests.rs"]
mod doc_tests;

#[cfg(test)]
#[path = "global_options_table_controls.rs"]
mod table_controls;

#[cfg(test)]
#[path = "global_options_table_tests.rs"]
mod table_tests;
