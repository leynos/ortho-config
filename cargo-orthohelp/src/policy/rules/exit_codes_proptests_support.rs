//! Strategies and linear oracle for the exit-code coverage properties.
//!
//! The oracle restates ADR-0041 independently of the production predicates
//! over the raw class list and code pairs, so a rule that stops firing, fires
//! for a covered class, or reports the wrong set fails rather than passing
//! silently.

use proptest::collection::vec;
use proptest::prelude::*;

use ortho_config::agent_context::{
    ExitClass, ExitCode, OutputContract, RendererRecord, StdoutPurpose,
};
use ortho_config::{AgentCommand, AgentContext, InteractionMode, MutationEffect, RendererContract};

/// Valid names the generator draws from, including one deliberately invalid.
pub(super) const CLASS_POOL: [&str; 6] =
    ["success", "usage", "io_failure", "tool", "Bad Name", "dup"];

/// Numeric codes the generator can assign, including zero and 255.
pub(super) const CODE_POOL: [u8; 5] = [0, 2, 5, 6, 255];

/// Expected finding category for one command occurrence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Expected {
    /// One `exit_code_invalid` finding.
    Invalid,
    /// One `exit_code_missing` finding for the named class.
    Missing(String),
}

/// Generates one class name from the small pool.
pub(super) fn class_name() -> impl Strategy<Value = String> {
    prop::sample::select(&CLASS_POOL[..]).prop_map(str::to_owned)
}

/// Generates one declared class with a possibly blank meaning.
pub(super) fn exit_class() -> impl Strategy<Value = ExitClass> {
    (class_name(), prop_oneof![Just("meaning"), Just(" ")]).prop_map(|(name, meaning)| ExitClass {
        name,
        meaning: meaning.to_owned(),
    })
}

/// Generates a unique-keyed code map from the small code pool.
pub(super) fn code_map() -> impl Strategy<Value = Vec<(u8, String)>> {
    vec((any::<bool>(), class_name()), CODE_POOL.len()).prop_map(|entries| {
        CODE_POOL
            .iter()
            .zip(entries)
            .filter_map(|(code, (include, class))| include.then_some((*code, class)))
            .collect()
    })
}

/// Generates an output block with arbitrary declarations.
pub(super) fn output_block() -> impl Strategy<Value = OutputContract> {
    (
        vec(exit_class(), 0..=4),
        code_map(),
        any::<Option<bool>>(),
        prop_oneof![
            Just(None),
            Just(Some(StdoutPurpose::Data)),
            Just(Some(StdoutPurpose::Summary)),
        ],
    )
        .prop_map(|(classes, codes, supports_json, stdout)| OutputContract {
            supports_json,
            stdout,
            stderr_diagnostics: None,
            exit_classes: classes,
            exit_codes: codes
                .into_iter()
                .map(|(code, class)| (code, ExitCode { class }))
                .collect(),
        })
}

/// Generates unrelated renderer declarations the rule must ignore.
fn renderer() -> impl Strategy<Value = RendererContract> {
    (any::<bool>(), any::<bool>()).prop_map(|(human, machine)| RendererContract {
        human: RendererRecord {
            supported: human,
            ..RendererRecord::default()
        },
        machine: RendererRecord {
            supported: machine,
            ..RendererRecord::default()
        },
    })
}

/// Generates a command with a short path drawn from a small pool, so repeated
/// paths occur.
pub(super) fn command() -> impl Strategy<Value = AgentCommand> {
    (
        vec(
            prop::sample::select(&["alpha", "beta", "gamma"][..]).prop_map(str::to_owned),
            1..=2,
        ),
        prop_oneof![Just(None), output_block().prop_map(Some)],
        renderer(),
        any::<Option<bool>>(),
    )
        .prop_map(|(path, output, renderer, canonical_verb)| AgentCommand {
            path,
            summary: None,
            canonical_verb: canonical_verb.map(|yes| {
                if yes {
                    "get".to_owned()
                } else {
                    "list".to_owned()
                }
            }),
            inputs: Vec::new(),
            output_modes: vec!["text".to_owned()],
            interaction_mode: InteractionMode::NonInteractive,
            mutation_effect: MutationEffect::ReadOnly,
            bypass_flag: None,
            dry_run_flag: None,
            async_submission: None,
            delivery_route: None,
            pagination: None,
            examples: Vec::new(),
            renderer,
            output,
        })
}

/// Generates a complete context of 0 through 32 commands.
pub(super) fn context() -> impl Strategy<Value = AgentContext> {
    vec(command(), 0..=32).prop_map(|commands| {
        let mut context = AgentContext::new("exit-code-proptest");
        context.commands = commands;
        context
    })
}

/// Linear oracle: whether `name` satisfies the protocol grammar.
fn oracle_valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_lowercase())
        && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
}

/// Linear oracle: the findings one command's declaration must produce.
fn oracle_for_output(output: Option<&OutputContract>) -> Vec<Expected> {
    let Some(contract) = output else {
        return Vec::new();
    };
    if contract.exit_classes.is_empty() && contract.exit_codes.is_empty() {
        return Vec::new();
    }
    if oracle_class_defects(contract) || oracle_code_defects(contract) {
        return vec![Expected::Invalid];
    }
    oracle_missing_classes(contract)
}

/// Linear oracle: whether a class is malformed, blank or repeated.
fn oracle_class_defects(contract: &OutputContract) -> bool {
    contract
        .exit_classes
        .iter()
        .enumerate()
        .any(|(index, class)| {
            !oracle_valid_name(&class.name)
                || class.meaning.trim().is_empty()
                || contract
                    .exit_classes
                    .iter()
                    .take(index)
                    .any(|seen| seen.name == class.name)
        })
}

/// Linear oracle: whether a mapping is dangling or gives one class two roles.
fn oracle_code_defects(contract: &OutputContract) -> bool {
    let dangling = contract.exit_codes.values().any(|entry| {
        !contract
            .exit_classes
            .iter()
            .any(|class| class.name == entry.class)
    });
    let mixed_role = contract.exit_codes.get(&0).is_some_and(|success| {
        contract
            .exit_codes
            .iter()
            .any(|(code, entry)| *code > 0 && entry.class == success.class)
    });
    dangling || mixed_role
}

/// Linear oracle: every declared class left without a numeric code.
fn oracle_missing_classes(contract: &OutputContract) -> Vec<Expected> {
    contract
        .exit_classes
        .iter()
        .filter(|class| {
            !contract
                .exit_codes
                .values()
                .any(|entry| entry.class == class.name)
        })
        .map(|class| Expected::Missing(class.name.clone()))
        .collect()
}

/// Linear oracle: the ordered findings for a whole context.
///
/// Each entry pairs the one-based command occurrence (its position in
/// command-path order) with the expected finding category. The path itself is
/// not echoed by the rule, so the oracle deliberately does not carry it.
pub(super) fn oracle_for_context(context: &AgentContext) -> Vec<(usize, Expected)> {
    let mut commands = context.commands.iter().collect::<Vec<_>>();
    commands.sort_by(|left, right| left.path.cmp(&right.path));
    let mut expected = Vec::new();
    for (index, command) in commands.into_iter().enumerate() {
        let occurrence = index + 1;
        for finding in oracle_for_output(command.output.as_ref()) {
            expected.push((occurrence, finding));
        }
    }
    expected
}
