//! Global option glossary lint for the agent-native policy report.
//!
//! This module implements the two rules that hold a declared command surface to
//! the human-facing global option glossary in
//! [`crate::policy::vocabulary::global_options`], which is also what
//! `docs/agent-native-cli-design.md` §5 specifies:
//!
//! - `agent-native.global-options.near-miss` (`global_option_near_miss`)
//!   reports a legacy or improvised spelling of a glossary concept.
//! - `agent-native.global-options.value` (`global_option_value`) reports a
//!   concept that takes a three-valued policy but is declared as a boolean.
//!
//! Both read only what agent context *declares*: a long name, a value type, and
//! enumerated values. Nothing is inferred from a name that merely resembles a
//! concept, and an absent concept is never a finding — a project that offers no
//! emoji, no pager, and no progress display hears nothing about them.
//!
//! # Scope
//!
//! Placement and declared evidence decide where a spelling is judged
//! (Decisions D4 and D5 of the execution plan for roadmap item `7.1.3`),
//! because agent context has no global-option marker and design §3.4.1 forbids
//! classifying an option as global by resemblance:
//!
//! - On a **root** command — one whose path has exactly one segment — a glossary
//!   spelling is reported whatever its declared form.
//! - On a **nested** command it is reported only when the declaration itself is
//!   evidence: it declares enumerated values containing every identifying value
//!   of the concept, or it is boolean for a concept with no value where the
//!   spelling is compound or is `accessible`.
//! - A structured-output spelling whose declared values exclude `json` is
//!   silent, because the declaration rules the concept out.
//! - Boolean `--progress` is reported on every command; boolean `--color`,
//!   `--emoji`, and `--accessibility` only on the root, so a domain command's
//!   own `--color` is left alone.
//!
//! The rule never claims an option is global, never compares declared value
//! sets with the glossary, and cannot see an option that never reaches agent
//! context.

use ortho_config::{AgentCommand, AgentContext, AgentInput};

use crate::policy::vocabulary::global_options::{
    GlobalOptionConcept, concept_for_long_name, near_miss_concept, replacement_hint,
};
use crate::policy::{
    ExceptionKind, ExceptionScope, PolicyMode, PolicyReport, PolicyResult, PolicySeverity,
};

use super::severity_for;
use crate::policy::Vocabulary;

/// Stable rule identifier for a legacy or improvised glossary spelling.
const NEAR_MISS_RULE_ID: &str = "agent-native.global-options.near-miss";

/// Machine-readable code emitted by [`NEAR_MISS_RULE_ID`].
const NEAR_MISS_CODE: &str = "global_option_near_miss";

/// Stable rule identifier for a boolean policy option.
const VALUE_RULE_ID: &str = "agent-native.global-options.value";

/// Machine-readable code emitted by [`VALUE_RULE_ID`].
const VALUE_CODE: &str = "global_option_value";

/// The concept whose canonical option is the structured-output flag.
const STRUCTURED_OUTPUT: &str = "structured-output";

/// The only accepted value that identifies the structured-output concept.
///
/// `--json` has no closed value set: it is a switch, so `accepted_values` is
/// empty. A nested `--output-format` declaring `json` still identifies the
/// concept, which is why this value is supplied here rather than in the table.
const JSON_VALUE: &str = "json";

/// Position of a command in the tree, which decides how much evidence is owed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// A command whose path has exactly one segment.
    Root,
    /// Any other command, including one with an empty path.
    Nested,
}

/// The form an input is declared with, as far as policy can see.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Declared {
    /// Declared as a boolean, whatever values are also recorded.
    Boolean,
    /// Declared with enumerated values, folded to ASCII lowercase.
    Enumerated(Vec<String>),
    /// Declared as neither a boolean nor an enumeration.
    Other,
}

/// Why one input is a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Violation {
    /// A legacy or improvised spelling of `concept`.
    NearMiss {
        /// The concept the spelling is a near miss for.
        concept: &'static GlobalOptionConcept,
        /// Whether the message must say other declared values may remain.
        ///
        /// True for a structured-output spelling that is not declared
        /// boolean: the author is told to expose `--json`, not to delete a
        /// domain format that legitimately lives beside it.
        keeps_values: bool,
    },
    /// A concept with a three-valued policy declared as a boolean.
    BooleanPolicy(&'static GlobalOptionConcept),
}

/// Runs the global option rules over a compiled agent context.
///
/// The function is total. [`PolicyMode::Off`] returns an empty report without
/// evaluating anything, and `warn` and `deny` produce the same findings with
/// the mode's severity, whatever policy mode the context itself records.
///
/// Findings are ordered by command path, and equal paths keep the order the
/// context declares. Each input yields at most one finding, and an input whose
/// spelling is covered by a `flag` exception in the context's policy is silent.
///
/// # Examples
///
/// A root command's `--no-emoji` is a near miss, and the finding names the
/// canonical usage in both the message and the machine-readable replacement:
///
/// ```
/// use cargo_orthohelp::policy::PolicyMode;
/// use cargo_orthohelp::policy::rules::global_options::check_global_options;
/// use ortho_config::{AgentContext, AgentInput};
///
/// let mut context: AgentContext = serde_json::from_value(serde_json::json!({
///     "schema_version": "1",
///     "kind": "demo.agent_context",
///     "package": "demo",
///     "commands": [{
///         "path": ["demo"],
///         "inputs": [{
///             "name": "no_emoji",
///             "long": "no-emoji",
///             "value_type": "bool"
///         }]
///     }]
/// }))
/// .expect("the example context should decode");
///
/// let report = check_global_options(&context, PolicyMode::Warn);
/// assert_eq!(report.summary.warn, 1);
/// let finding = report.results.first().expect("one finding is emitted");
/// assert_eq!(finding.code, "global_option_near_miss");
/// assert_eq!(finding.replacement.as_deref(), Some("--emoji auto|always|never"));
///
/// // A project that declares no glossary spelling hears nothing.
/// context.commands[0].inputs = vec![AgentInput {
///     name: "target".to_owned(),
///     long: Some("target".to_owned()),
///     value_type: None,
///     required: false,
///     default: None,
///     enum_values: Vec::new(),
/// }];
/// assert!(check_global_options(&context, PolicyMode::Deny).results.is_empty());
/// ```
#[must_use]
pub fn check_global_options(context: &AgentContext, mode: PolicyMode) -> PolicyReport {
    if mode == PolicyMode::Off {
        return PolicyReport::with_details(mode, Vec::new(), Vec::new(), Vocabulary::canonical());
    }
    let severity = severity_for(mode);
    let scopes = exception_scopes(context);
    let mut results = Vec::new();
    for command in sorted_commands(context) {
        collect_command(command, &scopes, severity, &mut results);
    }
    PolicyReport::with_details(mode, results, Vec::new(), Vocabulary::canonical())
}

/// Borrows every configured exception as a scope.
///
/// An unknown wire kind yields no scope, so it covers nothing.
fn exception_scopes(context: &AgentContext) -> Vec<ExceptionScope<'_>> {
    context
        .policy
        .exceptions
        .iter()
        .filter_map(ExceptionScope::from_wire)
        .collect()
}

/// Returns the context's commands in path order, keeping encounter order.
///
/// `sort_by` is stable, so two commands with equal paths keep the order the
/// context declares them in.
fn sorted_commands(context: &AgentContext) -> Vec<&AgentCommand> {
    let mut commands = context.commands.iter().collect::<Vec<_>>();
    commands.sort_by(|left, right| left.path.cmp(&right.path));
    commands
}

/// Records at most one finding for every input of one command.
fn collect_command(
    command: &AgentCommand,
    scopes: &[ExceptionScope<'_>],
    severity: PolicySeverity,
    out: &mut Vec<PolicyResult>,
) {
    let place = place(command);
    for input in &command.inputs {
        let Some(name) = normalized_name(input) else {
            continue;
        };
        let Some(violation) = classify(name, place, &declared_form(input)) else {
            continue;
        };
        if is_covered(scopes, name, &command.path) {
            continue;
        }
        out.push(finding(&command.path, name, violation, severity));
    }
}

/// Returns whether a `flag` exception covers this name on this path.
fn is_covered(scopes: &[ExceptionScope<'_>], name: &str, path: &[String]) -> bool {
    scopes
        .iter()
        .any(|scope| scope.covers(ExceptionKind::Flag, name, path))
}

/// Returns the input's long name with every leading `-` removed.
///
/// `None` when the input declares no long name or only dashes, because a name
/// that is empty after normalization cannot spell anything.
fn normalized_name(input: &AgentInput) -> Option<&str> {
    input
        .long
        .as_deref()
        .map(|long| long.trim_start_matches('-'))
        .filter(|name| !name.is_empty())
}

/// Classifies how an input is declared.
///
/// A boolean wins over any recorded values: the projection always records
/// `bool` without values for a boolean field, but a handwritten context could
/// carry both, and a boolean option cannot supply an enumerated value.
fn declared_form(input: &AgentInput) -> Declared {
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

/// Returns where a command sits in the tree.
const fn place(command: &AgentCommand) -> Place {
    if command.path.len() == 1 {
        Place::Root
    } else {
        Place::Nested
    }
}

/// Returns the values that identify a concept, ignoring ASCII case.
///
/// These are the concept's accepted values, or `json` for the
/// structured-output concept. Every other concept has none, so a nested
/// declaration can never be positive evidence for it.
fn identifying_values(concept: &GlobalOptionConcept) -> Vec<String> {
    if concept.concept == STRUCTURED_OUTPUT {
        return vec![JSON_VALUE.to_owned()];
    }
    concept
        .accepted_values
        .iter()
        .map(|value| value.to_ascii_lowercase())
        .collect()
}

/// Returns whether a nested declaration is evidence for its concept.
///
/// Two shapes count. A declaration with enumerated values is evidence when it
/// names every identifying value of the concept. A boolean declaration is
/// evidence when the concept takes no free value and the spelling is compound
/// (so it is not a plausible domain word) or is `accessible`, whose boolean
/// form design §5 itself names.
fn is_evidence(concept: &GlobalOptionConcept, name: &str, declared: &Declared) -> bool {
    match declared {
        // "Takes no free value" is the placeholder's absence, not the
        // accepted-value list: `--no-emoji` is a near miss of the *policy*
        // concept `--emoji`, so requiring an empty value set here would make
        // the roadmap's own example silent.
        Declared::Boolean => {
            concept.placeholder.is_none() && (name.contains('-') || name == "accessible")
        }
        Declared::Enumerated(values) => {
            let indentifying = identifying_values(concept);
            !indentifying.is_empty() && indentifying.iter().all(|value| values.contains(value))
        }
        Declared::Other => false,
    }
}

/// Returns whether a declaration rules its concept out.
///
/// Only structured output has this shape: a spelling that declares enumerated
/// values without `json` says the option is a different format entirely, so
/// advising `--json` would contradict the declaration.
fn is_counter_evidence(concept: &GlobalOptionConcept, declared: &Declared) -> bool {
    concept.concept == STRUCTURED_OUTPUT
        && matches!(declared, Declared::Enumerated(values) if !values.iter().any(|value| value == JSON_VALUE))
}

/// Decides the verdict for one input, reading nothing but its three inputs.
///
/// The order is deliberate: a concept the declaration rules out is silent even
/// on the root, a near miss is judged by placement and evidence, and a boolean
/// policy option is judged last because its spelling is canonical.
fn classify(name: &str, place: Place, declared: &Declared) -> Option<Violation> {
    if let Some(concept) = near_miss_concept(name) {
        return near_miss_verdict(concept, name, place, declared);
    }
    boolean_policy_verdict(name, place, declared)
}

/// Decides the verdict for a spelling that is a near miss of `concept`.
///
/// Split from [`classify`] so each branch holds one decision: whether the
/// declaration rules the concept out, and whether the placement or the
/// declaration's own evidence puts it in scope.
fn near_miss_verdict(
    concept: &'static GlobalOptionConcept,
    name: &str,
    place: Place,
    declared: &Declared,
) -> Option<Violation> {
    if is_counter_evidence(concept, declared) {
        return None;
    }
    let is_judged = place == Place::Root || is_evidence(concept, name, declared);
    is_judged.then_some(Violation::NearMiss {
        concept,
        keeps_values: concept.concept == STRUCTURED_OUTPUT && *declared != Declared::Boolean,
    })
}

/// Decides the verdict for a canonical name declared as a boolean.
fn boolean_policy_verdict(name: &str, place: Place, declared: &Declared) -> Option<Violation> {
    let concept = concept_for_long_name(name)?;
    if *declared != Declared::Boolean {
        return None;
    }
    let is_policy = !concept.accepted_values.is_empty();
    let is_judged = place == Place::Root || concept.concept == "progress";
    (is_policy && is_judged).then_some(Violation::BooleanPolicy(concept))
}

/// Builds one finding from the path, the spelling, and the violation.
///
/// The function deliberately does not receive the declared values: the message
/// must never echo them (design §5), and the type signature is what keeps that
/// true rather than a review note.
fn finding(
    path: &[String],
    name: &str,
    violation: Violation,
    severity: PolicySeverity,
) -> PolicyResult {
    let rendered_path = path.join(" ");
    match violation {
        Violation::NearMiss {
            concept,
            keeps_values,
        } => {
            let message = if keeps_values {
                format!(
                    "command `{rendered_path}` declares `--{name}`, a near miss for the structured-output option; expose `--json` (other `--{name}` values may remain if declared)"
                )
            } else {
                format!(
                    "command `{rendered_path}` declares `--{name}`, a near miss for the {} option; use `{}`",
                    concept.concept,
                    replacement_hint(concept)
                )
            };
            PolicyResult::new(NEAR_MISS_RULE_ID, NEAR_MISS_CODE, severity, message)
                .with_replacement(replacement_hint(concept))
        }
        Violation::BooleanPolicy(concept) => PolicyResult::new(
            VALUE_RULE_ID,
            VALUE_CODE,
            severity,
            format!(
                "command `{rendered_path}` declares `--{name}` as a boolean; use `{}`",
                replacement_hint(concept)
            ),
        )
        .with_replacement(replacement_hint(concept)),
    }
}
