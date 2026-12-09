//! Generated command surfaces and an independent oracle for the vocabulary rules.
//!
//! The oracle restates contracts C1, C2 and C4 over the literal five spellings.
//! It calls neither the shared table nor [`ExceptionScope`](crate::policy::ExceptionScope),
//! so a rule that stops firing, fires for an undeclared value, or mis-scopes an
//! exception disagrees with it rather than with itself.

use proptest::prelude::*;

use ortho_config::agent_context::PolicyException as WireException;
use ortho_config::{AgentCommand, AgentContext, AgentInput, InteractionMode, MutationEffect};

use crate::policy::PolicyMode;
use crate::policy::PolicyReport;

/// Verbs the generator may place at the end of a path, canonical and not.
const VERBS: &[&str] = &["info", "ls", "get", "list", "status", "export"];

/// Long flag names the generator may declare, off policy and not.
const FLAGS: &[&str] = &[
    "format",
    "output",
    "skip-confirmations",
    "--format",
    "json",
    "force",
    "colour",
];

/// Declared enumerated values the generator may attach.
const VALUES: &[&str] = &["json", "Json", "JSON", "text", "yaml", "compact", ""];

/// Path prefixes the generator may build on, including a group named `info`.
const PREFIXES: &[&[&str]] = &[
    &["tool"],
    &["tool", "widgets"],
    &["system", "info"],
    &["nested_fixture"],
];

/// One generated input: a long name, an optional value type, and values.
#[derive(Debug, Clone)]
pub(super) struct GeneratedInput {
    /// Long name, or `None` for a positional.
    long: Option<String>,
    /// Whether the input is typed as a path.
    is_path: bool,
    /// Declared enumerated values.
    values: Vec<String>,
}

/// One generated exception: kind string, name, and scope index.
#[derive(Debug, Clone)]
pub(super) struct GeneratedException {
    /// Wire kind, which may be one this crate does not recognize.
    kind: String,
    /// Exception name.
    name: String,
    /// Scope, already joined, or `None` for global.
    scope: Option<String>,
}

/// Builds one input from its generated parts.
fn build_input(input: &GeneratedInput) -> AgentInput {
    let name = input
        .long
        .as_deref()
        .unwrap_or("value")
        .trim_start_matches('-')
        .to_owned();
    AgentInput {
        name,
        long: input.long.clone(),
        value_type: Some(if input.is_path { "path" } else { "string" }.to_owned()),
        required: false,
        default: None,
        enum_values: input.values.clone(),
        positional: None,
        value_name: None,
        short: None,
        last: false,
    }
}

/// Builds one command from its generated parts.
pub(super) fn build_command(path: &[String], inputs: &[GeneratedInput]) -> AgentCommand {
    AgentCommand {
        path: path.to_vec(),
        summary: None,
        canonical_verb: None,
        inputs: inputs.iter().map(build_input).collect(),
        output_modes: Vec::new(),
        interaction_mode: InteractionMode::NonInteractive,
        mutation_effect: MutationEffect::ReadOnly,
        bypass_flag: None,
        dry_run_flag: None,
        async_submission: None,
        delivery_route: None,
        pagination: None,
        examples: Vec::new(),
        renderer: ortho_config::RendererContract::default(),
        output: None,
    }
}

/// Builds one wire exception from its generated parts.
fn build_exception(exception: &GeneratedException) -> WireException {
    WireException {
        kind: exception.kind.clone(),
        name: exception.name.clone(),
        command_path: exception.scope.clone(),
    }
}

/// Generates one input.
fn input_strategy() -> impl Strategy<Value = GeneratedInput> {
    (
        prop::option::of(prop::sample::select(FLAGS.to_vec())),
        any::<bool>(),
        prop::collection::vec(prop::sample::select(VALUES.to_vec()), 0..=3),
    )
        .prop_map(|(long, is_path, values)| GeneratedInput {
            long: long.map(str::to_owned),
            is_path,
            values: values.into_iter().map(str::to_owned).collect(),
        })
}

/// Generates a length-two-or-more command path.
pub(super) fn path_strategy() -> impl Strategy<Value = Vec<String>> {
    (
        prop::sample::select(PREFIXES.to_vec()),
        prop::sample::select(VERBS.to_vec()),
        // A trailing segment makes a generated path the parent of another one,
        // so contexts that contain both a group and its child are reachable and
        // the leaf rule is exercised by generation rather than only by the
        // fixed witness.
        prop::option::of(prop::sample::select(VERBS.to_vec())),
    )
        .prop_map(|(prefix, verb, child)| {
            let mut path = prefix
                .iter()
                .map(|segment| (*segment).to_owned())
                .collect::<Vec<_>>();
            path.push(verb.to_owned());
            if let Some(trailing) = child {
                path.push(trailing.to_owned());
            }
            path
        })
}

/// One generated context: commands and exceptions that may name its paths.
pub(super) fn context_strategy() -> impl Strategy<Value = (Vec<AgentCommand>, Vec<WireException>)> {
    prop::collection::vec(
        (
            path_strategy(),
            prop::collection::vec(input_strategy(), 0..=3),
        ),
        0..=8,
    )
    .prop_flat_map(|commands| {
        // The choices include `None` so a global exception is reachable by
        // construction; without it the oracle would only ever see scoped
        // exceptions, and over-broad global suppression would go untested.
        let mut scopes = commands
            .iter()
            .map(|(path, _)| Some(path.join(" ")))
            .collect::<Vec<_>>();
        scopes.push(Some("unrelated command".to_owned()));
        scopes.push(None);
        let exceptions = prop::collection::vec(
            (
                prop::sample::select(vec!["verb", "flag", "positional"]),
                prop::sample::select(
                    [
                        "info",
                        "ls",
                        "format",
                        "-format",
                        "--format",
                        "skip-confirmations",
                    ]
                    .to_vec(),
                ),
                prop::sample::select(scopes),
            )
                .prop_map(|(kind, name, scope)| GeneratedException {
                    kind: kind.to_owned(),
                    name: name.to_owned(),
                    scope,
                }),
            0..=3,
        );
        let built = commands
            .into_iter()
            .map(|(path, inputs)| build_command(&path, &inputs))
            .collect::<Vec<_>>();
        exceptions.prop_map(move |generated| {
            (
                built.clone(),
                generated.iter().map(build_exception).collect(),
            )
        })
    })
}

/// Builds a context from generated commands and exceptions.
pub(super) fn context(commands: Vec<AgentCommand>, exceptions: Vec<WireException>) -> AgentContext {
    let mut context = AgentContext::new("vocabulary-proptest");
    context.commands = commands;
    context.policy.exceptions = exceptions;
    context
}

/// Returns whether `command` is a leaf in `commands`.
fn is_leaf(commands: &[AgentCommand], command: &AgentCommand) -> bool {
    !commands
        .iter()
        .any(|other| other.path.len() > command.path.len() && other.path.starts_with(&command.path))
}

/// The literal off-policy verb table, restated independently.
fn verb_replacement(verb: &str) -> Option<&'static str> {
    match verb {
        "info" => Some("get"),
        "ls" => Some("list"),
        _ => None,
    }
}

/// The literal off-policy flag rule, restated independently.
fn flag_replacement(input: &AgentInput) -> Option<(&'static str, &'static str)> {
    let long = input.long.as_deref()?;
    let bare = long.trim_start_matches('-');
    if bare == "skip-confirmations" {
        return Some(("--force", "plain"));
    }
    if bare == "format" || bare == "output" {
        let declares_json = input
            .enum_values
            .iter()
            .any(|value| value.eq_ignore_ascii_case("json"));
        return declares_json.then_some(("--json", "structured"));
    }
    None
}

/// Returns whether a literal wire exception covers a candidate.
///
/// This restates the old `names_match`/`scope_matches` pair over the literal
/// spellings and deliberately shares no code with the production matcher.
fn literal_covers(exceptions: &[WireException], kind: &str, name: &str, path: &[String]) -> bool {
    exceptions.iter().any(|exception| {
        exception.kind == kind
            && match kind {
                "flag" => exception.name.trim_start_matches('-') == name.trim_start_matches('-'),
                _ => exception.name == name,
            }
            && exception
                .command_path
                .as_deref()
                .is_none_or(|scope| scope == path.join(" "))
    })
}

/// One expected finding, reduced to the fields the oracle can predict.
pub(super) type Expected = (String, String, Option<String>);

/// Re-derives the expected findings for a context and mode.
pub(super) fn oracle(
    commands: &[AgentCommand],
    exceptions: &[WireException],
    mode: PolicyMode,
) -> Vec<Expected> {
    if mode == PolicyMode::Off {
        return Vec::new();
    }
    let mut ordered = commands.iter().collect::<Vec<_>>();
    ordered.sort_by(|left, right| left.path.cmp(&right.path));

    let mut expected = Vec::new();
    for command in ordered {
        let path = command.path.join(" ");
        if command.path.len() >= 2 && is_leaf(commands, command) {
            let verb = command.path.last().map(String::as_str).unwrap_or_default();
            if let Some(replacement) = verb_replacement(verb)
                && !literal_covers(exceptions, "verb", verb, &command.path)
            {
                expected.push((
                    verb_message(&path, verb, replacement),
                    "noncanonical_verb".to_owned(),
                    Some(replacement.to_owned()),
                ));
            }
        }
        expected.extend(flag_expectation(command, exceptions, &path));
    }
    expected
}

/// Predicts the flag findings for one command, independently of the rule.
fn flag_expectation(
    command: &AgentCommand,
    exceptions: &[WireException],
    path: &str,
) -> Vec<Expected> {
    command
        .inputs
        .iter()
        .filter_map(|input| {
            let (replacement, class) = flag_replacement(input)?;
            let bare = input
                .long
                .as_deref()
                .unwrap_or_default()
                .trim_start_matches('-');
            if literal_covers(exceptions, "flag", bare, &command.path) {
                return None;
            }
            let message = match class {
                "structured" => structured_message(path, bare, replacement),
                _ => plain_message(path, bare, replacement),
            };
            Some((
                message,
                "noncanonical_flag".to_owned(),
                Some(replacement.to_owned()),
            ))
        })
        .collect()
}

/// The verb message template, restated.
fn verb_message(path: &str, verb: &str, replacement: &str) -> String {
    format!("command `{path}` uses off-policy verb `{verb}`; use `{replacement}`")
}

/// The structured-flag message template, restated.
fn structured_message(path: &str, flag: &str, replacement: &str) -> String {
    format!(
        "command `{path}` declares `--{flag} json`, which selects structured output; expose `{replacement}` (other `--{flag}` values may remain)"
    )
}

/// The plain-flag message template, restated.
fn plain_message(path: &str, flag: &str, replacement: &str) -> String {
    format!("command `{path}` declares off-policy flag `--{flag}`; use `{replacement}`")
}

/// Reduces a report to the comparable sequence, preserving order.
pub(super) fn comparable(report: &PolicyReport) -> Vec<Expected> {
    report
        .results
        .iter()
        .map(|finding| {
            (
                finding.message.clone(),
                finding.code.clone(),
                finding.replacement.clone(),
            )
        })
        .collect()
}

/// Sorts expected findings so a multiset comparison ignores report order.
pub(super) fn sorted(mut findings: Vec<Expected>) -> Vec<Expected> {
    findings.sort();
    findings
}
