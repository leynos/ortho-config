//! Exit-code taxonomy lint rules for the agent-native policy report.
//!
//! This module implements two independent, opt-in rules over declared
//! exit-code metadata:
//!
//! - `agent-native.output.exit-codes` ([`check_exit_codes`]) inspects the
//!   *declared* taxonomy of each command in a compiled [`AgentContext`] and
//!   reports every class without a numeric mapping (`exit_code_missing`) or a
//!   taxonomy that contradicts the contract (`exit_code_invalid`). It is a
//!   static coverage check: a clean report proves nothing about what an
//!   application writes at runtime, and zero applicable commands establish no
//!   compliance at all.
//! - `agent-native.output.json-diagnostics` ([`check_json_diagnostics`])
//!   compares typed observed failure records from one failed invocation with
//!   the selected command's taxonomy and observed process status. It owns no
//!   subprocess, stream capture, framing or JSON parsing, so a caller supplies
//!   the command identity, the real process status and the complete failure
//!   records already translated into [`DiagnosticRecord`] values (the JSON wire
//!   contract lives in the `cargo_orthohelp::diagnostic_records` adapter). The
//!   rule cannot establish provenance or notice a record its caller withheld.
//!
//! Neither rule is part of `--check-agent-native`: that path evaluates
//! configuration only and carries no command metadata. Both are library APIs
//! over a compiled agent context, like
//! [`check_output`](super::output::check_output), and neither extends any
//! existing policy group.
//!
//! The contract follows ADR-0041 and `docs/agent-native-cli-design.md`
//! §6.2.2. Codes are command-local unsigned bytes: zero denotes success when
//! mapped, several positive codes may map to the same class (an alias), and no
//! class may be mapped by both zero and a positive code. Every declared class
//! must own at least one code; the rule deliberately includes documented
//! successes, because a name such as `success` is not a reliable discriminator
//! and legacy declarations carry no role marker.
//!
//! Static coverage findings never echo the command path: they identify each
//! command occurrence by its one-based position in command-path order and echo
//! a declared class name only after it matches the protocol grammar
//! `[a-z][a-z0-9_]*`. Observed findings name only the one-based record index,
//! the observed status and the expected relation. Neither rule exposes raw
//! diagnostics, untrusted field text, secrets or sensitive paths.

use std::collections::{BTreeMap, BTreeSet};

use ortho_config::agent_context::{ExitClass, ExitCode, OutputContract};
use ortho_config::{AgentCommand, AgentContext};

use super::severity_for;
use crate::policy::{PolicyMode, PolicyReport, PolicyResult, PolicySeverity, Vocabulary};

mod json_diagnostics;
mod record;

#[cfg(test)]
mod json_diagnostics_message_tests;

#[cfg(test)]
mod json_diagnostics_proptests;

#[cfg(test)]
mod json_diagnostics_tests;

#[cfg(test)]
mod message_tests;

pub use json_diagnostics::check_json_diagnostics;
pub use record::{DiagnosticRecord, FailureRecord};

/// Stable policy rule identifier for declared exit-code coverage.
const RULE_ID: &str = "agent-native.output.exit-codes";

/// Machine-readable code for a contradictory taxonomy.
const INVALID_CODE: &str = "exit_code_invalid";

/// Machine-readable code for a declared class with no numeric code.
const MISSING_CODE: &str = "exit_code_missing";

/// Runs the exit-code coverage rule over a compiled agent context.
///
/// The function is total: [`PolicyMode::Off`] returns an empty report without
/// evaluating the rule. Otherwise each command occurrence is inspected
/// independently, in command-path order, with equal paths keeping their
/// encounter order and never being deduplicated.
///
/// Findings identify a command occurrence by its one-based position in that
/// sorted order. The command path itself is never echoed: a hand-built
/// [`AgentCommand`] can carry a sensitive path, and ADR-0041 forbids sensitive
/// paths in messages. The position still distinguishes equal-path siblings and
/// keeps the report in the same order as the input.
///
/// For one command occurrence:
///
/// - an absent output block, or an output block with neither classes nor
///   codes, makes no claim and yields no finding;
/// - a malformed class list (an invalid name, a blank meaning, or a repeated
///   name), a code targeting an undeclared class, or a class mapped by both
///   code `0` and a positive code yields exactly one `exit_code_invalid`
///   finding for that occurrence;
/// - otherwise one `exit_code_missing` finding is emitted for each declared
///   class with no code, in declaration order.
///
/// A command whose declared classes are all covered yields nothing; a context
/// with no applicable declarations also yields nothing, which establishes no
/// compliance. Every report advertises the canonical vocabulary.
///
/// # Examples
///
/// A class with no numeric mapping fails in `deny` mode, while a fully mapped
/// taxonomy is silent:
///
/// ```
/// use cargo_orthohelp::policy::PolicyMode;
/// use cargo_orthohelp::policy::rules::exit_codes::check_exit_codes;
/// use ortho_config::AgentContext;
///
/// let context: AgentContext = serde_json::from_value(serde_json::json!({
///     "schema_version": "1",
///     "kind": "demo.agent_context",
///     "package": "demo",
///     "commands": [{
///         "path": ["demo", "run"],
///         "interaction_mode": "non_interactive",
///         "mutation_effect": "read_only",
///         "output": {
///             "exit_classes": [
///                 {"name": "success", "meaning": "the run finished"},
///                 {"name": "usage", "meaning": "the invocation was invalid"}
///             ],
///             "exit_codes": {"0": {"class": "success"}}
///         }
///     }]
/// }))
/// .expect("the example context should decode");
///
/// let report = check_exit_codes(&context, PolicyMode::Deny);
/// assert_eq!(
///     report.summary.deny,
///     1,
///     "the uncovered `usage` class should produce one deny finding"
/// );
/// let finding = report.results.first().expect("one finding is emitted");
/// assert_eq!(
///     finding.code,
///     "exit_code_missing",
///     "the finding should report the uncovered class as `exit_code_missing`"
/// );
/// assert!(
///     finding.message.contains("usage"),
///     "the finding should name the uncovered class: {}",
///     finding.message
/// );
/// ```
#[must_use]
pub fn check_exit_codes(context: &AgentContext, mode: PolicyMode) -> PolicyReport {
    if mode == PolicyMode::Off {
        return PolicyReport::with_details(mode, Vec::new(), Vec::new(), Vocabulary::canonical());
    }
    let severity = severity_for(mode);
    let mut commands = context.commands.iter().collect::<Vec<_>>();
    commands.sort_by(|left, right| left.path.cmp(&right.path));
    let mut results = Vec::new();
    for (index, command) in commands.into_iter().enumerate() {
        let occurrence = index + 1;
        collect_exit_code_findings(command, occurrence, severity, &mut results);
    }
    PolicyReport::with_details(mode, results, Vec::new(), Vocabulary::canonical())
}

/// Records the coverage findings for one command occurrence.
///
/// `occurrence` is the one-based position of the command in command-path
/// order. It identifies the command without echoing its path. An absent output
/// block is undeclared and produces nothing. A contradictory taxonomy produces
/// one finding and suppresses the per-class coverage findings, because a class
/// list that is not well-formed has no reliable set of names to report against.
fn collect_exit_code_findings(
    command: &AgentCommand,
    occurrence: usize,
    severity: PolicySeverity,
    out: &mut Vec<PolicyResult>,
) {
    let Some(output) = command.output.as_ref() else {
        return;
    };
    let defects = taxonomy_defects(&output.exit_classes, &output.exit_codes);
    if !defects.is_empty() {
        out.push(PolicyResult::new(
            RULE_ID,
            INVALID_CODE,
            severity,
            invalid_taxonomy_message(occurrence, &defects),
        ));
        return;
    }
    for name in uncovered_classes(output) {
        out.push(PolicyResult::new(
            RULE_ID,
            MISSING_CODE,
            severity,
            missing_code_message(occurrence, name),
        ));
    }
}

/// Returns every contradiction between the declared classes and codes.
///
/// Defects are plain-English fragments without untrusted field text: a class
/// name is echoed only after it matches the protocol grammar
/// `[a-z][a-z0-9_]*` and the command declares that name, and an undeclared
/// code target is never echoed. The list is deterministic: malformed
/// class-list entries in declaration order, then dangling targets in numeric
/// code order, then mixed-role classes in declaration order, with repeats
/// removed.
pub(super) fn taxonomy_defects(
    classes: &[ExitClass],
    codes: &BTreeMap<u8, ExitCode>,
) -> Vec<String> {
    let mut defects = Vec::new();
    collect_class_list_defects(classes, &mut defects);
    collect_dangling_target_defects(classes, codes, &mut defects);
    collect_mixed_role_defects(classes, codes, &mut defects);
    defects
}

/// Collects invalid names, blank meanings, and repeated class names.
fn collect_class_list_defects(classes: &[ExitClass], defects: &mut Vec<String>) {
    let mut seen = BTreeSet::new();
    for class in classes {
        let valid_name = is_valid_class_name(&class.name);
        if !valid_name {
            push_unique(
                defects,
                "a class name does not match `[a-z][a-z0-9_]*`".to_owned(),
            );
        }
        if class.meaning.trim().is_empty() {
            push_unique(defects, blank_meaning_defect(class, valid_name));
        }
        if !seen.insert(class.name.as_str()) {
            push_unique(defects, duplicate_name_defect(class, valid_name));
        }
    }
}

/// Describes a class whose declared meaning is blank or whitespace only.
fn blank_meaning_defect(class: &ExitClass, valid_name: bool) -> String {
    if valid_name {
        format!("class `{}` has a blank meaning", class.name)
    } else {
        "a class has a blank meaning".to_owned()
    }
}

/// Describes a class name declared more than once in one command.
fn duplicate_name_defect(class: &ExitClass, valid_name: bool) -> String {
    if valid_name {
        format!("class `{}` is declared more than once", class.name)
    } else {
        "a class name is declared more than once".to_owned()
    }
}

/// Collects codes that name a class the command never declared.
///
/// The target name is never echoed: it is not a declared class, so it has not
/// passed the grammar gate the message contract applies to named classes, and
/// a hand-built [`AgentCommand`] can put sensitive text there.
fn collect_dangling_target_defects(
    classes: &[ExitClass],
    codes: &BTreeMap<u8, ExitCode>,
    defects: &mut Vec<String>,
) {
    let declared = declared_names(classes);
    for (code, entry) in codes {
        if declared.contains(entry.class.as_str()) {
            continue;
        }
        push_unique(defects, format!("code {code} targets an undeclared class"));
    }
}

/// Collects classes mapped by both success code `0` and a positive code.
///
/// The class name is echoed only when the command declares it and it matches
/// the protocol grammar; an undeclared target is described generically for the
/// same reason as in [`collect_dangling_target_defects`].
fn collect_mixed_role_defects(
    classes: &[ExitClass],
    codes: &BTreeMap<u8, ExitCode>,
    defects: &mut Vec<String>,
) {
    let success = codes.get(&0).map(|entry| entry.class.as_str());
    let positive = codes
        .range(1..)
        .map(|(_, entry)| entry.class.as_str())
        .collect::<BTreeSet<_>>();
    let Some(success_name) = success else {
        return;
    };
    if !positive.contains(success_name) {
        return;
    }
    let declared = declared_names(classes);
    let message = if declared.contains(success_name) && is_valid_class_name(success_name) {
        format!("class `{success_name}` is mapped by both success code 0 and a failure code")
    } else {
        "a class is mapped by both success code 0 and a failure code".to_owned()
    };
    push_unique(defects, message);
}

/// Returns the declared class names as a set.
fn declared_names(classes: &[ExitClass]) -> BTreeSet<&str> {
    classes.iter().map(|class| class.name.as_str()).collect()
}

/// Returns the declared class names with no numeric mapping, in order.
fn uncovered_classes(output: &OutputContract) -> Vec<&str> {
    let covered = output
        .exit_codes
        .values()
        .map(|entry| entry.class.as_str())
        .collect::<BTreeSet<_>>();
    output
        .exit_classes
        .iter()
        .map(|class| class.name.as_str())
        .filter(|name| !covered.contains(name))
        .collect()
}

/// Whether `name` matches the protocol grammar `[a-z][a-z0-9_]*`.
fn is_valid_class_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_lowercase())
        && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
}

/// Appends `message` unless an identical defect is already recorded.
fn push_unique(defects: &mut Vec<String>, message: String) {
    if !defects.contains(&message) {
        defects.push(message);
    }
}

/// Explains why a taxonomy is invalid and how to correct it.
///
/// `occurrence` is the one-based command position in command-path order. The
/// path is never echoed, because a hand-built [`AgentCommand`] can carry a
/// sensitive path (ADR-0041).
fn invalid_taxonomy_message(occurrence: usize, defects: &[String]) -> String {
    format!(
        "the command at position {occurrence} in command-path order declares an invalid exit-code taxonomy: {}; declare each class with `output(exit_class(name = \"…\", meaning = \"…\"))` and map it with `output(exit_code(code = N, class = \"…\"))`, or correct the class it names",
        defects.join("; ")
    )
}

/// Explains which class lacks a mapping and how to declare one.
///
/// `occurrence` is the one-based command position in command-path order, used
/// instead of echoing the command path.
fn missing_code_message(occurrence: usize, name: &str) -> String {
    format!(
        "the command at position {occurrence} in command-path order declares exit class `{name}` with no numeric code; add `output(exit_code(code = N, class = \"{name}\"))` to its arguments struct, or correct the class declaration if this class does not exist"
    )
}
