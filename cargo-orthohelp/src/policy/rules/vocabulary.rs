//! Off-policy vocabulary lint rules for the agent-native policy report.
//!
//! This module implements the two `agent-native.vocabulary.*` rules. They read
//! the command surface recorded in a compiled [`AgentContext`] and report the
//! spellings `docs/agent-native-cli-design.md` §5 disallows:
//!
//! - `noncanonical_verb`: a *leaf* command with at least two path segments
//!   whose final segment is `info` or `ls`. The root segment is the binary
//!   name, not a verb, and in the design's noun-then-verb grammar a group such
//!   as `system info status` uses `info` as a noun, so only a leaf is a verb.
//! - `noncanonical_flag`: an input whose long name is `--skip-confirmations`,
//!   or is `--format`/`--output` and declares the value `json`. A bare
//!   `--format` or `--output` is a legitimate domain option — `--output` is
//!   conventionally a destination path — so only the `json` value is off
//!   policy, and other values, including `text`, are left to the project.
//!
//! The rules never infer semantics the metadata does not state (§8.1). In
//! particular the `--format` and `--output` rules see declared values only, and
//! the derive records those only through
//! `#[ortho_config(value(type = "enum(...)"))]`; a clap `ValueEnum` reaches
//! agent context as nothing, so an unannotated `--format` produces no finding.
//! That limit is documented rather than papered over.
//!
//! Candidates are computed without regard to mode or exceptions, then filtered
//! by the shared [`ExceptionScope`] and mapped to a severity. Keeping those
//! stages separate is what makes the exception, locality, and determinism
//! contracts hold: adding an exception can only remove a finding, and mode can
//! only relabel one.

use ortho_config::agent_context::PolicyException;
use ortho_config::{AgentCommand, AgentContext, AgentInput};

use crate::policy::config::PolicyInputs;
use crate::policy::config::rule_levels::{
    VOCABULARY_NONCANONICAL_FLAG, VOCABULARY_NONCANONICAL_VERB, apply_rule_levels,
};
use crate::policy::vocabulary::global_options::{
    off_policy_flag_replacement, off_policy_verb_replacement,
};
use crate::policy::{
    ExceptionKind, ExceptionScope, PolicyMode, PolicyReport, PolicyResult, PolicySeverity,
    Vocabulary,
};

/// Stable policy rule identifier for an off-policy command verb.
const VERB_RULE_ID: &str = VOCABULARY_NONCANONICAL_VERB;

/// Machine-readable code for an off-policy command verb.
const VERB_CODE: &str = "noncanonical_verb";

/// Stable policy rule identifier for an off-policy flag spelling.
const FLAG_RULE_ID: &str = VOCABULARY_NONCANONICAL_FLAG;

/// Machine-readable code for an off-policy flag spelling.
const FLAG_CODE: &str = "noncanonical_flag";

/// Which of the three message templates a candidate uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CandidateClass {
    /// A leaf command whose final segment is an off-policy verb.
    Verb,
    /// A flag whose `json` value selects structured output.
    StructuredFlag,
    /// A flag whose spelling alone is off policy.
    PlainFlag,
}

/// One off-policy spelling found in the command surface, before filtering.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Candidate {
    /// Which template this candidate's message uses.
    class: CandidateClass,
    /// Full command path the spelling appears on.
    path: Vec<String>,
    /// Verb name or bare flag name, without leading dashes.
    spelling: String,
    /// Canonical replacement from the shared table.
    replacement: &'static str,
}

impl Candidate {
    /// Returns the exception kind that can excuse this candidate.
    const fn exception_kind(&self) -> ExceptionKind {
        match self.class {
            CandidateClass::Verb => ExceptionKind::Verb,
            CandidateClass::StructuredFlag | CandidateClass::PlainFlag => ExceptionKind::Flag,
        }
    }

    /// Returns the finding code for this candidate's rule.
    const fn code(&self) -> &'static str {
        match self.class {
            CandidateClass::Verb => VERB_CODE,
            CandidateClass::StructuredFlag | CandidateClass::PlainFlag => FLAG_CODE,
        }
    }

    /// Returns the stable rule identifier for this candidate's rule.
    const fn rule_id(&self) -> &'static str {
        match self.class {
            CandidateClass::Verb => VERB_RULE_ID,
            CandidateClass::StructuredFlag | CandidateClass::PlainFlag => FLAG_RULE_ID,
        }
    }

    /// Renders the diagnostic, whose template is fixed by the class.
    fn message(&self) -> String {
        let path = self.path.join(" ");
        let spelling = &self.spelling;
        let replacement = self.replacement;
        match self.class {
            CandidateClass::Verb => {
                format!("command `{path}` uses off-policy verb `{spelling}`; use `{replacement}`")
            }
            CandidateClass::StructuredFlag => format!(
                "command `{path}` declares `--{spelling} json`, which selects structured output; expose `{replacement}` (other `--{spelling}` values may remain)"
            ),
            CandidateClass::PlainFlag => format!(
                "command `{path}` declares off-policy flag `--{spelling}`; use `{replacement}`"
            ),
        }
    }
}

/// Runs the vocabulary rules over a compiled agent context.
///
/// The function is total: [`PolicyMode::Off`] returns an empty report without
/// evaluating a rule. Otherwise one finding is emitted per off-policy leaf verb
/// and per off-policy input, in command-path order, with the verb finding
/// before that command's flag findings and flags in input order.
/// Per-rule levels in [`PolicyInputs`] replace each finding's severity or
/// suppress it with `off` after exceptions have filtered the candidates. Both
/// the enforcing and the suppressed report advertise the canonical vocabulary,
/// matching [`check_behaviour`](super::behaviour::check_behaviour) and
/// [`check_output`](super::output::check_output).
///
/// Exceptions come from `context.policy.exceptions`, which
/// [`apply_policy_to_context`](crate::agent_context::apply_policy_to_context) fills from the
/// configured policy, so what the rule suppresses is exactly what agents are
/// told.
///
/// # Examples
///
/// ```rust
/// use cargo_orthohelp::policy::{PolicyInputs, PolicyMode};
/// use cargo_orthohelp::policy::rules::vocabulary::check_vocabulary;
/// use ortho_config::AgentContext;
///
/// let context: AgentContext = serde_json::from_value(serde_json::json!({
///     "schema_version": "1",
///     "kind": "demo.agent_context",
///     "package": "demo",
///     "commands": [{ "path": ["demo", "info"] }]
/// }))
/// .expect("the example context should decode");
///
/// let report = check_vocabulary(&context, PolicyMode::Deny, &PolicyInputs::default());
///
/// assert_eq!(report.summary.deny, 1);
/// assert_eq!(
///     report.results.first().and_then(|finding| finding.replacement.as_deref()),
///     Some("get")
/// );
/// ```
#[must_use]
pub fn check_vocabulary(
    context: &AgentContext,
    mode: PolicyMode,
    inputs: &PolicyInputs,
) -> PolicyReport {
    if mode == PolicyMode::Off {
        return PolicyReport::with_details(mode, Vec::new(), Vec::new(), Vocabulary::canonical());
    }
    let scopes = exception_scopes(&context.policy.exceptions);
    let results = candidates(context)
        .into_iter()
        .filter(|candidate| !is_covered(&scopes, candidate))
        .map(|candidate| finding(&candidate, severity_for(mode)))
        .collect();
    let levelled = apply_rule_levels(mode, results, inputs);
    PolicyReport::with_details(mode, levelled, Vec::new(), Vocabulary::canonical())
}

/// Reads the agent context's wire exceptions as shared scopes.
///
/// An exception whose `kind` this crate does not recognize yields `None` and so
/// covers nothing; forward tolerance must not widen what an exception silences.
fn exception_scopes(exceptions: &[PolicyException]) -> Vec<ExceptionScope<'_>> {
    exceptions
        .iter()
        .filter_map(ExceptionScope::from_wire)
        .collect()
}

/// Returns whether some scope excuses the candidate.
fn is_covered(scopes: &[ExceptionScope<'_>], candidate: &Candidate) -> bool {
    let kind = candidate.exception_kind();
    scopes
        .iter()
        .any(|scope| scope.covers(kind, &candidate.spelling, &candidate.path))
}

/// Projects the enforcement mode onto the severity of one finding.
///
/// `Off` is handled by [`check_vocabulary`] before any candidate survives, so
/// it maps to `Warn` only to keep the function total.
const fn severity_for(mode: PolicyMode) -> PolicySeverity {
    match mode {
        PolicyMode::Deny => PolicySeverity::Deny,
        _ => PolicySeverity::Warn,
    }
}

/// Builds one finding from a candidate.
fn finding(candidate: &Candidate, severity: PolicySeverity) -> PolicyResult {
    PolicyResult::new(
        candidate.rule_id(),
        candidate.code(),
        severity,
        candidate.message(),
    )
    .with_replacement(candidate.replacement)
}

/// Collects every off-policy spelling in the command surface, in report order.
///
/// Command paths are sorted stably, so equal paths keep context order; each
/// command contributes its verb finding before its flag findings, and flags
/// keep input order.
fn candidates(context: &AgentContext) -> Vec<Candidate> {
    let mut commands = context.commands.iter().collect::<Vec<_>>();
    commands.sort_by(|left, right| left.path.cmp(&right.path));

    let mut out = Vec::new();
    for command in commands {
        if is_leaf(context, command) {
            push_verb_candidate(command, &mut out);
        }
        for input in &command.inputs {
            push_flag_candidate(command, input, &mut out);
        }
    }
    out
}

/// Returns whether no other command's path extends this one.
///
/// A group is never a verb; only the most specific command name is.
fn is_leaf(context: &AgentContext, command: &AgentCommand) -> bool {
    !context
        .commands
        .iter()
        .any(|other| other.path.len() > command.path.len() && other.path.starts_with(&command.path))
}

/// Records a verb candidate when the leaf's final segment is off policy.
fn push_verb_candidate(command: &AgentCommand, out: &mut Vec<Candidate>) {
    // A one-segment path is the binary name, and the root is never a verb.
    if command.path.len() < 2 {
        return;
    }
    let Some(verb) = command.path.last() else {
        return;
    };
    let Some(replacement) = off_policy_verb_replacement(verb) else {
        return;
    };
    out.push(Candidate {
        class: CandidateClass::Verb,
        path: command.path.clone(),
        spelling: verb.clone(),
        replacement,
    });
}

/// Records a flag candidate when the input's long name is off policy.
///
/// One finding is emitted per input, never per matching value. Inputs without
/// a long name are positionals and carry no flag spelling to judge.
fn push_flag_candidate(command: &AgentCommand, input: &AgentInput, out: &mut Vec<Candidate>) {
    let Some(long) = input.long.as_deref() else {
        return;
    };
    let bare = long.trim_start_matches('-');
    // The table's shape decides the class: a replacement that does not depend
    // on a value is the plain spelling; otherwise the flag is value-sensitive
    // and only a declared `json` value makes it off policy.
    let (replacement, class) = if let Some(replacement) = off_policy_flag_replacement(bare, None) {
        (replacement, CandidateClass::PlainFlag)
    } else {
        let Some(declared) = json_value(&input.enum_values) else {
            return;
        };
        let Some(replacement) = off_policy_flag_replacement(bare, Some(declared)) else {
            return;
        };
        (replacement, CandidateClass::StructuredFlag)
    };
    out.push(Candidate {
        class,
        path: command.path.clone(),
        spelling: bare.to_owned(),
        replacement,
    });
}

/// Returns the declared value that equals `json` ignoring ASCII case.
///
/// The author's spelling is returned rather than the literal so the value the
/// table judges is the one the metadata declared.
fn json_value(values: &[String]) -> Option<&str> {
    values
        .iter()
        .find(|value| value.eq_ignore_ascii_case("json"))
        .map(String::as_str)
}
