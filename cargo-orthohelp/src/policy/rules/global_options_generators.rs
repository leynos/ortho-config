//! Generated inputs and contexts for the global option properties.
//!
//! The generators build interesting cases by construction rather than sampling
//! uniformly: names come from the glossary, its near neighbours, and plausible
//! domain words; declarations cover every form the model distinguishes; paths
//! include the empty and three-segment shapes; and exceptions vary their kind,
//! name, and scope so coverage, scope mismatch, and kind mismatch are each
//! reachable.

use proptest::collection::vec;
use proptest::prelude::*;

use ortho_config::agent_context::PolicyException;
use ortho_config::{AgentCommand, AgentContext, AgentInput, InteractionMode, MutationEffect};

use crate::policy::{PolicyMode, PolicyReport, PolicySeverity};

/// The checker signature the properties and their controls share.
pub type Checker = fn(&AgentContext, PolicyMode) -> PolicyReport;

/// Names the generator draws from: table spellings, canonical names, and
/// plausible domain words, so both verdicts are reachable.
const NAMES: [&str; 16] = [
    "no-emoji",
    "colour-policy",
    "output-format",
    "diag-json",
    "columns",
    "silent",
    "text",
    "accessible",
    "color",
    "progress",
    "width",
    "locale",
    "verbose",
    "target",
    "format",
    "host",
];

/// Paths the generator can place a command at.
const PATHS: [&[&str]; 5] = [
    &["demo"],
    &["demo", "build"],
    &["demo", "render"],
    &["demo", "render", "deep"],
    &[],
];

/// Values the generator draws enumerated declarations from.
const VALUES: [&str; 7] = ["auto", "always", "never", "on", "off", "json", "foreign"];

/// Generates a path from the fixed set, including the empty and deep paths.
pub(super) fn any_path() -> impl Strategy<Value = Vec<String>> {
    (0..PATHS.len()).prop_map(|index| {
        PATHS
            .get(index)
            .copied()
            .unwrap_or(&["demo"])
            .iter()
            .map(|segment| (*segment).to_owned())
            .collect()
    })
}

/// Generates one input, covering every declaration class the model has.
pub(super) fn any_input() -> impl Strategy<Value = AgentInput> {
    let long = prop_oneof![
        Just(None),
        Just(Some(String::new())),
        Just(Some("--".to_owned())),
        (0..NAMES.len()).prop_map(|index| {
            let name = NAMES.get(index).copied().unwrap_or("target");
            Some(name.to_owned())
        }),
        (0..NAMES.len()).prop_map(|index| {
            let name = NAMES.get(index).copied().unwrap_or("target");
            Some(format!("--{name}"))
        }),
        (0..NAMES.len()).prop_map(|index| {
            let name = NAMES.get(index).copied().unwrap_or("target");
            Some(format!("---{name}"))
        }),
    ];
    let value_type = prop_oneof![
        Just(None),
        Just(Some("bool".to_owned())),
        Just(Some("string".to_owned())),
        Just(Some("list".to_owned())),
    ];
    let values = vec(
        (0..VALUES.len())
            .prop_map(|index| VALUES.get(index).copied().unwrap_or("foreign").to_owned()),
        0..=3,
    );
    (long, value_type, values).prop_map(|(declared_long, declared_type, enum_values)| AgentInput {
        name: "generated".to_owned(),
        long: declared_long,
        value_type: declared_type,
        required: false,
        default: None,
        enum_values,
    })
}

/// Generates one command with any number of inputs.
pub(super) fn any_command() -> impl Strategy<Value = AgentCommand> {
    (any_path(), vec(any_input(), 0..3)).prop_map(|(path, inputs)| AgentCommand {
        path,
        summary: None,
        canonical_verb: None,
        inputs,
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
    })
}

/// Generates one exception whose name, scope, and kind all vary.
///
/// The name is drawn from the spellings present plus a decoy, so coverage,
/// scope mismatch, and kind mismatch are each reachable.
pub(super) fn any_exception() -> impl Strategy<Value = PolicyException> {
    let kind = prop_oneof![
        Just("flag".to_owned()),
        Just("verb".to_owned()),
        Just("subcommand".to_owned()),
    ];
    let name = (0..NAMES.len()).prop_map(|index| {
        let name = NAMES.get(index).copied().unwrap_or("target");
        format!("--{name}")
    });
    let scope = prop_oneof![
        Just(None),
        Just(Some("demo".to_owned())),
        Just(Some("demo build".to_owned())),
        Just(Some("unrelated".to_owned())),
    ];
    (kind, name, scope).prop_map(
        |(exception_kind, exception_name, command_path)| PolicyException {
            kind: exception_kind,
            name: exception_name,
            command_path,
        },
    )
}

/// Generates a whole context, including its own advertised policy mode.
pub(super) fn any_context() -> impl Strategy<Value = AgentContext> {
    (
        vec(any_command(), 0..4),
        vec(any_exception(), 0..3),
        prop_oneof![
            Just(ortho_config::agent_context::PolicyMode::Off),
            Just(ortho_config::agent_context::PolicyMode::Warn),
            Just(ortho_config::agent_context::PolicyMode::Deny),
        ],
    )
        .prop_map(|(commands, exceptions, agent_native)| {
            let mut context = AgentContext::new("generated");
            context.commands = commands;
            context.policy.exceptions = exceptions;
            context.policy.agent_native = agent_native;
            context
        })
}

/// Projects the mode onto the severity of a finding, as the report requires.
pub(super) fn severity_of(mode: PolicyMode) -> PolicySeverity {
    match mode {
        PolicyMode::Warn => PolicySeverity::Warn,
        _ => PolicySeverity::Deny,
    }
}
