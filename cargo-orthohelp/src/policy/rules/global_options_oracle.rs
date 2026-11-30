//! Independent model of the global option rules, for the property tests.
//!
//! The oracle re-derives a whole report from the context with its own loops. It
//! restates the glossary's spellings and accepted values as literals rather than
//! reading `GLOBAL_OPTION_CONCEPTS`, so the rule and the model cannot agree by
//! sharing a table, a helper, or a mistake.
//!
//! What it deliberately does not restate is the *specification* of the rules:
//! the placement, evidence, counter-evidence, and boolean-policy clauses below
//! are a transcription of the abstract model in that item's execution plan. A
//! reviewer who reads both should find the same three definitions.
//!
//! # Model
//!
//! - `name(i)` is the input's `long` with every leading `-` removed; empty means
//!   no verdict.
//! - `declared(i)` is `Boolean` when `value_type` is exactly `"bool"`, otherwise
//!   `Enumerated` when `enum_values` is non-empty (folded to ASCII lowercase),
//!   otherwise `Other`.
//! - `place(c)` is `Root` when the path has exactly one segment, else `Nested`.
//! - A near miss is reported when the placement is root, or the declaration is
//!   evidence for its concept, unless it is counter-evidence.
//! - A boolean canonical name is reported when its concept is a policy and the
//!   placement is root or the concept is progress.
//! - Findings sort by path (stable), then by input order, and one `flag`
//!   exception with the same name and an absent or equal path suppresses one.

use ortho_config::{AgentCommand, AgentContext, AgentInput};

use crate::policy::{PolicyMode, PolicyReport, PolicyResult, PolicySeverity, Vocabulary};

/// Table rows the oracle restates: concept, canonical, accepted values, and
/// whether the concept takes a free value.
const CONCEPTS: [(&str, &str, &[&str], bool); 11] = [
    ("structured-output", "json", &[], false),
    ("plain-output", "plain", &[], false),
    ("colour", "color", &["auto", "always", "never"], false),
    ("emoji", "emoji", &["auto", "always", "never"], false),
    ("progress", "progress", &["auto", "always", "never"], false),
    (
        "accessibility",
        "accessibility",
        &["auto", "on", "off"],
        false,
    ),
    ("pager", "no-pager", &[], false),
    ("width", "width", &[], true),
    ("locale", "locale", &[], true),
    ("quiet", "quiet", &[], false),
    ("verbose", "verbose", &[], false),
];

/// Near-miss spelling to concept, restated from design §5.
const NEAR_MISSES: [(&str, &str); 20] = [
    ("output-format", "structured-output"),
    ("diag-json", "structured-output"),
    ("json-output", "structured-output"),
    ("text", "plain-output"),
    ("plain-output", "plain-output"),
    ("colour", "colour"),
    ("colour-policy", "colour"),
    ("color-policy", "colour"),
    ("no-emoji", "emoji"),
    ("emoji-policy", "emoji"),
    ("progress-policy", "progress"),
    ("accessible", "accessibility"),
    ("accessibility-mode", "accessibility"),
    ("no-paging", "pager"),
    ("disable-pager", "pager"),
    ("columns", "width"),
    ("terminal-width", "width"),
    ("lang", "locale"),
    ("language", "locale"),
    ("silent", "quiet"),
];

/// The concept whose free value the usage text renders as `<columns>`.
const STRUCTURED_OUTPUT: &str = "structured-output";

/// Returns the row for a concept name.
fn concept_row(
    name: &str,
) -> Option<&'static (&'static str, &'static str, &'static [&'static str], bool)> {
    CONCEPTS.iter().find(|(concept, ..)| *concept == name)
}

/// Returns the row whose canonical name is `spelling`, without its dashes.
fn canonical_row(
    spelling: &str,
) -> Option<&'static (&'static str, &'static str, &'static [&'static str], bool)> {
    CONCEPTS
        .iter()
        .find(|(_, canonical, ..)| *canonical == spelling)
}

/// Returns the concept a near-miss spelling belongs to.
fn near_miss_row(spelling: &str) -> Option<&'static str> {
    NEAR_MISSES
        .iter()
        .find(|(near, _)| *near == spelling)
        .map(|(_, concept)| *concept)
}

/// Renders the canonical usage text for a concept, from the restated row.
fn usage(concept: &str) -> Option<String> {
    let (_, canonical, accepted, placeholder) = concept_row(concept)?;
    let mut text = (*canonical).to_owned();
    if !accepted.is_empty() {
        text.push(' ');
        text.push_str(&accepted.join("|"));
    } else if *placeholder {
        text.push_str(match concept {
            "width" => " <columns>",
            _ => " <locale>",
        });
    }
    Some(format!("--{text}"))
}

/// The declared form of one input, as the model sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Declared {
    /// `value_type` is exactly `bool`.
    Boolean,
    /// Non-empty `enum_values`, folded to ASCII lowercase.
    Enumerated(Vec<String>),
    /// Anything else.
    Other,
}

/// Reads the declared form of an input.
pub fn declared(input: &AgentInput) -> Declared {
    if input.value_type.as_deref() == Some("bool") {
        return Declared::Boolean;
    }
    if input.enum_values.is_empty() {
        return Declared::Other;
    }
    Declared::Enumerated(
        input
            .enum_values
            .iter()
            .map(|value| value.to_ascii_lowercase())
            .collect(),
    )
}

/// Reads an input's normalized name, or `None` when it has none.
pub fn name(input: &AgentInput) -> Option<&str> {
    input
        .long
        .as_deref()
        .map(|long| long.trim_start_matches('-'))
        .filter(|name| !name.is_empty())
}

/// Returns where a command sits in the tree.
pub fn is_root(command: &AgentCommand) -> bool {
    command.path.len() == 1
}

/// Returns whether a nested declaration is evidence for a concept.
fn is_evidence(concept: &str, spelling: &str, declared: &Declared) -> bool {
    let Some((_, _, accepted, placeholder)) = concept_row(concept) else {
        return false;
    };
    match declared {
        Declared::Boolean => !*placeholder && (spelling.contains('-') || spelling == "accessible"),
        Declared::Enumerated(values) => {
            let identifying: Vec<String> = if concept == STRUCTURED_OUTPUT {
                vec!["json".to_owned()]
            } else {
                accepted
                    .iter()
                    .map(|value| (*value).to_ascii_lowercase())
                    .collect()
            };
            !identifying.is_empty() && identifying.iter().all(|value| values.contains(value))
        }
        Declared::Other => false,
    }
}

/// Returns whether a declaration rules a structured-output spelling out.
fn is_counter_evidence(concept: &str, declared: &Declared) -> bool {
    concept == STRUCTURED_OUTPUT
        && matches!(declared, Declared::Enumerated(values) if !values.iter().any(|value| value == "json"))
}

/// Returns whether a `flag` exception covers this name on this path.
fn is_covered(context: &AgentContext, spelling: &str, path: &[String]) -> bool {
    context.policy.exceptions.iter().any(|exception| {
        exception.kind == "flag"
            && exception.name.trim_start_matches('-') == spelling
            && exception
                .command_path
                .as_deref()
                .is_none_or(|scope| scope == path.join(" "))
    })
}

/// Everything one oracle finding is built from.
///
/// Grouped into a struct because the six values always travel together and the
/// repository caps a function at four parameters.
struct FindingRequest<'a> {
    /// Command path the finding names.
    path: &'a [String],
    /// Offending spelling, without dashes.
    spelling: &'a str,
    /// Concept the spelling belongs to.
    concept: &'a str,
    /// Whether the finding is a near miss rather than a boolean policy option.
    is_near_miss: bool,
    /// Declared form, which selects the structured-output template.
    declared: Declared,
    /// Severity the mode assigns.
    severity: PolicySeverity,
}

/// Builds one finding, following the decision log's templates.
fn finding(request: &FindingRequest<'_>) -> PolicyResult {
    let usage = usage(request.concept).unwrap_or_default();
    let rendered_path = request.path.join(" ");
    let spelling = request.spelling;
    let concept = request.concept;
    if request.is_near_miss {
        let message = if concept == STRUCTURED_OUTPUT && request.declared != Declared::Boolean {
            format!(
                "command `{rendered_path}` declares `--{spelling}`, a near miss for the structured-output option; expose `--json` (other `--{spelling}` values may remain if declared)"
            )
        } else {
            format!(
                "command `{rendered_path}` declares `--{spelling}`, a near miss for the {concept} option; use `{usage}`"
            )
        };
        PolicyResult::new(
            "agent-native.global-options.near-miss",
            "global_option_near_miss",
            request.severity,
            message,
        )
        .with_replacement(usage)
    } else {
        PolicyResult::new(
            "agent-native.global-options.value",
            "global_option_value",
            request.severity,
            format!(
                "command `{rendered_path}` declares `--{spelling}` as a boolean; use `{usage}`"
            ),
        )
        .with_replacement(usage)
    }
}

/// Builds the report the specification requires for `context` in `mode`.
///
/// The caller supplies the checker's severity projection so the oracle and the
/// checker are compared on findings alone; `INV-mode` separately pins that the
/// projection follows the mode argument rather than the context.
pub fn oracle_report(
    context: &AgentContext,
    mode: PolicyMode,
    severity: PolicySeverity,
) -> PolicyReport {
    if mode == PolicyMode::Off {
        return PolicyReport::with_details(mode, Vec::new(), Vec::new(), Vocabulary::canonical());
    }

    let mut commands: Vec<&AgentCommand> = context.commands.iter().collect();
    commands.sort_by(|left, right| left.path.cmp(&right.path));

    let mut results = Vec::new();
    for command in commands {
        for input in &command.inputs {
            if let Some(request) = request_for(context, command, input, severity) {
                results.push(finding(&request));
            }
        }
    }
    PolicyReport::with_details(mode, results, Vec::new(), Vocabulary::canonical())
}

/// Returns the request that yields a finding for one input, if any.
///
/// Splitting the per-input decision out of the walk keeps the traversal a
/// double loop over commands and inputs and puts the two verdict rules side by
/// side, which is how the model in the execution plan states them.
fn request_for<'a>(
    context: &AgentContext,
    command: &'a AgentCommand,
    input: &'a AgentInput,
    severity: PolicySeverity,
) -> Option<FindingRequest<'a>> {
    let spelling = name(input)?;
    let declared = declared(input);
    if is_covered(context, spelling, &command.path) {
        return None;
    }
    let root = is_root(command);
    if let Some(concept) = near_miss_row(spelling) {
        if is_counter_evidence(concept, &declared) {
            return None;
        }
        return (root || is_evidence(concept, spelling, &declared)).then_some(FindingRequest {
            path: &command.path,
            spelling,
            concept,
            is_near_miss: true,
            declared,
            severity,
        });
    }
    let (concept, _, accepted, _) = canonical_row(spelling).copied()?;
    let is_boolean_policy = declared == Declared::Boolean && !accepted.is_empty();
    (is_boolean_policy && (root || concept == "progress")).then_some(FindingRequest {
        path: &command.path,
        spelling,
        concept,
        is_near_miss: false,
        declared,
        severity,
    })
}
