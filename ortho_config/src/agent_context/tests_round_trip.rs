//! Property coverage for compact agent-context JSON round trips.

use super::*;
use crate::serialize_agent_context;
use proptest::{collection::vec, option, prelude::*};

#[path = "tests_round_trip_renderer.rs"]
mod renderer_strategies;
use renderer_strategies::*;

proptest! {
    #[test]
    fn to_json_always_round_trips(context in any_agent_context()) {
        let json = serialize_agent_context(&context).expect("serialize compact agent context");
        let parsed: AgentContext =
            serde_json::from_str(&json).expect("parse compact agent context");

        prop_assert_eq!(parsed, context);
    }
}

fn any_agent_context() -> impl Strategy<Value = AgentContext> {
    (
        package_name(),
        vec(any_agent_command(), 0..4),
        profiles_declaration(),
        vec(any_policy_exception(), 0..3),
    )
        .prop_map(|(package, commands, profiles, exceptions)| AgentContext {
            schema_version: ORTHO_AGENT_CONTEXT_SCHEMA_VERSION.to_owned(),
            kind: crate::agent_context_kind(&package),
            package,
            commands,
            profiles,
            feedback: SupportDeclaration { supported: false },
            policy: AgentPolicy {
                agent_native: PolicyMode::Warn,
                exceptions,
            },
            skill_manifests: Vec::new(),
        })
}

/// Generates unsupported and supported profile declarations so the round-trip
/// property covers the omitted-when-absent optional fields too.
fn profiles_declaration() -> impl Strategy<Value = ProfilesDeclaration> {
    prop_oneof![
        Just(ProfilesDeclaration::unsupported()),
        (
            Just(String::from("profile")),
            Just(String::from("PROFILE_FIXTURE")),
        )
            .prop_map(|(flag, env_var)| ProfilesDeclaration::supported(
                ProfileSelectionContract { flag, env_var }
            )),
    ]
}

fn any_policy_exception() -> impl Strategy<Value = PolicyException> {
    (
        prop_oneof![
            Just("verb".to_owned()),
            Just("flag".to_owned()),
            Just("future_kind".to_owned()),
        ],
        command_segment(),
        option::of(command_segment()),
    )
        .prop_map(|(kind, name, command_path)| PolicyException {
            kind,
            name,
            command_path,
        })
}

fn any_agent_command() -> impl Strategy<Value = AgentCommand> {
    (
        vec(command_segment(), 1..4),
        option::of(summary()),
        option::of(command_segment()),
        vec(any_agent_input(), 0..4),
        vec(output_mode(), 0..4),
        interaction_mode(),
        mutation_effect(),
        // proptest strategies only tuple up to twelve elements, so the two
        // flag-name strategies share one slot.
        (option::of(flag_name()), option::of(flag_name())),
        option::of(async_submission()),
        option::of(delivery_route()),
        option::of(pagination_contract()),
        // The same twelve-element ceiling keeps examples paired with the
        // renderer contract rather than in their own slot.
        (vec(any_agent_example(), 0..4), any_agent_renderer()),
    )
        .prop_map(
            |(
                path,
                summary,
                canonical_verb,
                inputs,
                output_modes,
                interaction_mode,
                mutation_effect,
                (bypass_flag, dry_run_flag),
                async_submission,
                delivery_route,
                pagination,
                (examples, renderer),
            )| AgentCommand {
                path,
                summary,
                canonical_verb,
                inputs,
                output_modes,
                interaction_mode,
                mutation_effect,
                bypass_flag,
                dry_run_flag,
                async_submission,
                delivery_route,
                pagination,
                examples,
                renderer,
                output: None,
            },
        )
}

fn any_agent_input() -> impl Strategy<Value = AgentInput> {
    (
        command_segment(),
        option::of(command_segment()),
        option::of(value_type()),
        any::<bool>(),
        option::of(summary()),
        vec(summary(), 0..4),
        option::of(1u16..=8),
        option::of(summary()),
        option::of(any::<char>()),
        any::<bool>(),
    )
        .prop_map(
            |(
                name,
                long,
                value_type,
                required,
                default,
                enum_values,
                positional,
                value_name,
                short,
                last,
            )| AgentInput {
                name,
                long,
                value_type,
                required,
                default,
                enum_values,
                positional,
                value_name,
                short,
                last,
            },
        )
}

fn any_agent_example() -> impl Strategy<Value = AgentExample> {
    (summary(), option::of(output_mode())).prop_map(|(command, output_mode)| AgentExample {
        command,
        output_mode,
    })
}

fn async_submission() -> impl Strategy<Value = AsyncSubmission> {
    (async_submission_mode(), option::of(summary()))
        .prop_map(|(mode, noun)| AsyncSubmission { mode, noun })
}

fn async_submission_mode() -> impl Strategy<Value = AsyncSubmissionMode> {
    prop_oneof![
        Just(AsyncSubmissionMode::Inline),
        Just(AsyncSubmissionMode::Submit),
    ]
}

fn delivery_route() -> impl Strategy<Value = DeliveryRoute> {
    (any::<bool>(), option::of(summary()))
        .prop_map(|(supported, target)| DeliveryRoute { supported, target })
}

fn pagination_contract() -> impl Strategy<Value = PaginationContract> {
    (option::of(command_segment()), option::of(command_segment())).prop_map(
        |(limit_input, cursor_input)| PaginationContract {
            limit_input,
            cursor_input,
        },
    )
}

fn output_mode() -> impl Strategy<Value = String> {
    prop_oneof![Just("json".to_owned()), Just("text".to_owned())]
}

fn value_type() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("string".to_owned()),
        Just("bool".to_owned()),
        Just("path".to_owned()),
        Just("enum".to_owned()),
    ]
}

fn interaction_mode() -> impl Strategy<Value = InteractionMode> {
    prop_oneof![
        Just(InteractionMode::Unknown),
        Just(InteractionMode::NonInteractive),
        Just(InteractionMode::Interactive),
    ]
}

fn mutation_effect() -> impl Strategy<Value = MutationEffect> {
    prop_oneof![
        Just(MutationEffect::Unknown),
        Just(MutationEffect::ReadOnly),
        Just(MutationEffect::Write),
        Just(MutationEffect::Delete),
        Just(MutationEffect::Submit),
    ]
}

fn package_name() -> impl Strategy<Value = String> {
    "[A-Za-z0-9_.-]{0,16}"
}

fn command_segment() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9-]{0,12}"
}

/// Generates flag names matching the grammar pinned by ADR-0010.
///
/// Bypass and dry-run declarations are restricted to
/// `--[a-z0-9]+(-[a-z0-9]+)*`, so the generator mirrors that pattern to keep
/// round-trip cases within the declared contract.
fn flag_name() -> impl Strategy<Value = String> {
    "--[a-z0-9]+(-[a-z0-9]+)*"
}

fn summary() -> impl Strategy<Value = String> {
    "[A-Za-z0-9 .,;-]{0,48}"
}

#[rstest]
fn unrecognized_exception_kind_survives_round_trip() {
    let context: AgentContext = serde_json::from_value(json!({
        "schema_version": "1",
        "kind": "future-cli.agent_context",
        "package": "future-cli",
        "commands": [],
        "policy": { "agent_native": "warn",
            "exceptions": [{ "kind": "resource-kind", "name": "remote" }] }
    }))
    .expect("unrecognized exception kind should deserialize");

    let exception = context
        .policy
        .exceptions
        .first()
        .expect("exception should survive");
    assert_eq!(exception.kind, "resource-kind");

    let value = serde_json::to_value(&context).expect("serialize context");
    let round_tripped = first_array_item(
        field(field(&value, "policy").expect("policy block"), "exceptions")
            .expect("exceptions list"),
    )
    .expect("exception entry");
    assert_eq!(
        field(round_tripped, "kind").expect("exception kind"),
        "resource-kind"
    );
}
