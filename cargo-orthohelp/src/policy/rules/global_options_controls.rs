//! Committed mutant checkers for the global option properties.
//!
//! A property that compares a checker with an oracle only means something if
//! breaking the checker breaks the property. Each control here is a deliberately
//! wrong checker that is first shown to *agree* with the real one on a
//! neighbouring input — so the control is not rejected merely for being a
//! different function — and then shown to fail its property on the input that
//! exercises the defect.
//!
//! The mutants are small restatements of the real rule rather than edits to it,
//! because a control that called the production classifier would be unable to
//! express the defect at all.

use ortho_config::{AgentCommand, AgentContext, AgentInput, InteractionMode, MutationEffect};

use super::global_options::check_global_options;
use crate::policy::{
    PolicyInputs, PolicyMode, PolicyReport, PolicyResult, PolicySeverity, Vocabulary,
};

/// Builds a one-input context at the root, for controls that need one.
pub(super) fn root_context(
    spelling: &str,
    value_type: Option<&str>,
    path: &[&str],
) -> AgentContext {
    let mut context = AgentContext::new("control");
    let mut command = AgentCommand {
        path: path.iter().map(|segment| (*segment).to_owned()).collect(),
        summary: None,
        canonical_verb: None,
        inputs: Vec::new(),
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
    };
    command.inputs.push(AgentInput {
        name: "field".to_owned(),
        long: Some(spelling.to_owned()),
        value_type: value_type.map(str::to_owned),
        required: false,
        default: None,
        enum_values: Vec::new(),
        positional: None,
        value_name: None,
        short: None,
        last: false,
    });
    context.commands.push(command);
    context
}

/// Returns a copy of `report` with its findings reversed.
pub(super) fn reversed(report: PolicyReport) -> PolicyReport {
    let mut results = report.results;
    results.reverse();
    PolicyReport::with_details(report.mode, results, report.exceptions, report.vocabulary)
}

/// Builds a report from raw results, as the mutants do.
pub(super) fn report_of(mode: PolicyMode, results: Vec<PolicyResult>) -> PolicyReport {
    PolicyReport::with_details(mode, results, Vec::new(), Vocabulary::canonical())
}

/// Reports an absent `--no-emoji` concept from nothing at all.
pub(super) fn reports_a_missing_option(
    context: &AgentContext,
    mode: PolicyMode,
    _inputs: &PolicyInputs,
) -> PolicyReport {
    let mut results = Vec::new();
    let names: Vec<&str> = context
        .commands
        .iter()
        .flat_map(|command| command.inputs.iter())
        .filter_map(|input| input.long.as_deref())
        .collect();
    if !names.iter().any(|name| name.contains("emoji")) {
        results.push(
            PolicyResult::new(
                "agent-native.global-options.near-miss",
                "global_option_near_miss",
                PolicySeverity::Deny,
                "a project with no emoji option is reported",
            )
            .with_replacement("--emoji auto|always|never"),
        );
    }
    report_of(mode, results)
}

/// Reports `--no-emoji` only when its canonical sibling is also absent.
pub(super) fn conditional_near_miss(
    context: &AgentContext,
    mode: PolicyMode,
    _inputs: &PolicyInputs,
) -> PolicyReport {
    let has_canonical = context
        .commands
        .iter()
        .flat_map(|command| command.inputs.iter())
        .filter_map(|input| input.long.as_deref())
        .any(|name| name.trim_start_matches('-') == "emoji");
    let mut results = Vec::new();
    if !has_canonical {
        results.extend(
            context
                .commands
                .iter()
                .filter(|command| declares_no_emoji(command))
                .map(|command| {
                    PolicyResult::new(
                        "agent-native.global-options.near-miss",
                        "global_option_near_miss",
                        PolicySeverity::Deny,
                        format!("command `{}` declares `--no-emoji`", command.path.join(" ")),
                    )
                    .with_replacement("--emoji auto|always|never")
                }),
        );
    }
    report_of(mode, results)
}

/// Returns whether a command declares `--no-emoji`.
fn declares_no_emoji(command: &AgentCommand) -> bool {
    command.inputs.iter().any(|input| {
        input
            .long
            .as_deref()
            .is_some_and(|name| name.trim_start_matches('-') == "no-emoji")
    })
}

/// Returns whether a command declares any enumerated value.
fn declares_enumeration(command: &AgentCommand) -> bool {
    command
        .inputs
        .iter()
        .any(|input| !input.enum_values.is_empty())
}

/// Reports only the first finding for each spelling across all commands.
pub(super) fn deduplicates_across_commands(
    context: &AgentContext,
    mode: PolicyMode,
    inputs: &PolicyInputs,
) -> PolicyReport {
    let mut report = check_global_options(context, mode, inputs);
    let mut seen: Vec<String> = Vec::new();
    report.results.retain(|finding| {
        let key = finding_attachment(finding);
        if seen.contains(&key) {
            return false;
        }
        seen.push(key);
        true
    });
    report
}

/// Walks the context in declaration order instead of path order.
pub(super) fn skips_the_sort(
    context: &AgentContext,
    mode: PolicyMode,
    inputs: &PolicyInputs,
) -> PolicyReport {
    let mut results = Vec::new();
    for command in &context.commands {
        let single = context_with_commands(std::slice::from_ref(command));
        results.extend(check_global_options(&single, mode, inputs).results);
    }
    report_of(mode, results)
}

/// Builds a context holding exactly the supplied commands.
pub(super) fn context_with_commands(commands: &[AgentCommand]) -> AgentContext {
    let mut context = AgentContext::new("control");
    context.commands = commands.to_vec();
    context
}

/// Appends the declared values to every finding's message.
///
/// The real rule never receives a declared value, so the defect this mutant
/// models is a builder that took the input as well. Appending each command's
/// values to that command's findings reproduces it without needing to know
/// which input produced which finding.
pub(super) fn echoes_declared_values(
    context: &AgentContext,
    mode: PolicyMode,
    inputs: &PolicyInputs,
) -> PolicyReport {
    let mut report = check_global_options(context, mode, inputs);
    let declared: Vec<String> = context
        .commands
        .iter()
        .map(|command| {
            command
                .inputs
                .iter()
                .flat_map(|input| input.enum_values.iter())
                .cloned()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    for finding in &mut report.results {
        for values in declared.iter().filter(|values| !values.is_empty()) {
            finding.message.push(' ');
            finding.message.push_str(values);
        }
    }
    report
}

/// Reads the context's advertised mode instead of the mode argument.
pub(super) fn reads_the_context_mode(
    context: &AgentContext,
    mode: PolicyMode,
    inputs: &PolicyInputs,
) -> PolicyReport {
    let _ = mode;
    let advertised = match context.policy.agent_native {
        ortho_config::agent_context::PolicyMode::Off => PolicyMode::Off,
        ortho_config::agent_context::PolicyMode::Warn => PolicyMode::Warn,
        ortho_config::agent_context::PolicyMode::Deny => PolicyMode::Deny,
    };
    check_global_options(context, advertised, inputs)
}

/// Matches exception names by prefix rather than by equality.
pub(super) fn scope_by_prefix(
    context: &AgentContext,
    mode: PolicyMode,
    inputs: &PolicyInputs,
) -> PolicyReport {
    let mut report = check_global_options(context, mode, inputs);
    report.results.retain(|finding| {
        let bare = finding_attachment(finding);
        !context.policy.exceptions.iter().any(|exception| {
            let exception_name = exception.name.trim_start_matches('-');
            exception_name.starts_with(&bare) || bare.starts_with(exception_name)
        })
    });
    report
}

/// Reads the spelling the finding's message names.
pub(super) fn finding_attachment(finding: &PolicyResult) -> String {
    finding
        .message
        .split("declares `--")
        .nth(1)
        .and_then(|rest| rest.split('`').next())
        .unwrap_or("")
        .to_owned()
}

/// Ignores an exception's scope, so a scoped exception covers every command.
pub(super) fn ignores_scope(
    context: &AgentContext,
    mode: PolicyMode,
    inputs: &PolicyInputs,
) -> PolicyReport {
    let mut unscoped = context.clone();
    for exception in &mut unscoped.policy.exceptions {
        exception.command_path = None;
    }
    check_global_options(&unscoped, mode, inputs)
}

/// Ignores an exception's kind, so a verb exception covers a flag.
pub(super) fn ignores_kind(
    context: &AgentContext,
    mode: PolicyMode,
    inputs: &PolicyInputs,
) -> PolicyReport {
    let mut any_kind = context.clone();
    for exception in &mut any_kind.policy.exceptions {
        exception.kind = "flag".to_owned();
    }
    check_global_options(&any_kind, mode, inputs)
}

/// Promotes every nested command for which `should_promote` holds to the root.
///
/// Promotion is how both "everything is evidence" mutants express their defect:
/// a command the real rule judges by its declaration becomes a command the real
/// rule judges by placement alone.
fn promote_nested(
    context: &AgentContext,
    mode: PolicyMode,
    inputs: &PolicyInputs,
    should_promote: impl Fn(&AgentCommand) -> bool,
) -> PolicyReport {
    let mut promoted = context.clone();
    for command in &mut promoted.commands {
        if command.path.len() > 1 && should_promote(command) {
            command.path = command
                .path
                .first()
                .map(|first| vec![first.clone()])
                .unwrap_or_default();
        }
    }
    check_global_options(&promoted, mode, inputs)
}

/// Treats a boolean declaration as evidence for every concept.
pub(super) fn any_boolean_is_evidence(
    context: &AgentContext,
    mode: PolicyMode,
    inputs: &PolicyInputs,
) -> PolicyReport {
    promote_nested(context, mode, inputs, |_| true)
}

/// Treats any enumerated declaration as evidence, whatever it names.
///
/// This is the "empty identifying set is a subset of everything" defect in the
/// form it can actually take: the mutant stops consulting the concept's
/// identifying values, so a nested `--columns` that declares unrelated values
/// becomes evidence although width has no identifying values at all.
pub(super) fn any_enumeration_is_evidence(
    context: &AgentContext,
    mode: PolicyMode,
    inputs: &PolicyInputs,
) -> PolicyReport {
    promote_nested(context, mode, inputs, declares_enumeration)
}

/// Drops the boolean-policy rule, reporting only near-miss spellings.
pub(super) fn drops_the_boolean_rule(
    context: &AgentContext,
    mode: PolicyMode,
    inputs: &PolicyInputs,
) -> PolicyReport {
    let mut report = check_global_options(context, mode, inputs);
    report
        .results
        .retain(|finding| finding.code == "global_option_near_miss");
    report
}
