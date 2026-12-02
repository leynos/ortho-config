//! Agent-context coverage for positional invocation details.
//!
//! Operand order is part of a command's invocation contract, so the bridge
//! carries the one-based index and the value name and lists operands ahead of
//! named flags.

use super::bridge_ir_to_agent_context;
use super::support::*;
use crate::schema::{CliMetadata, FieldMetadata, PositionalMetadata, ValueType};

/// How a fixture's CLI metadata names its argument.
#[derive(Clone, Copy)]
enum CliSpec {
    /// A flag with only a long spelling derived from the field name.
    Long,
    /// A flag whose only spelling is the given short character.
    Short(char),
    /// A positional operand at the given one-based index.
    Positional { index: u16, last: bool },
}

/// A string-valued field whose CLI metadata follows `spec`.
fn cli_field(name: &str, spec: CliSpec) -> FieldMetadata {
    let is_positional = matches!(spec, CliSpec::Positional { .. });
    let (long, short, positional) = match spec {
        CliSpec::Long => (Some(name.to_owned()), None, None),
        CliSpec::Short(short) => (None, Some(short), None),
        CliSpec::Positional { index, last } => (
            None,
            None,
            Some(PositionalMetadata::new(index).with_last(last)),
        ),
    };
    field(FieldParts {
        name,
        value: Some(ValueType::String),
        default: None,
        required: is_positional,
        cli: Some(CliMetadata {
            long,
            short,
            value_name: Some(name.to_uppercase()),
            multiple: false,
            takes_value: true,
            value_optional: false,
            possible_values: Vec::new(),
            hide_in_help: false,
            positional,
        }),
    })
}

#[test]
fn positional_inputs_are_ordered_by_index_and_carry_the_index() {
    let metadata = doc(DocSpec {
        app_name: "demo",
        bin_name: Some("demo-bin"),
        about_id: "root.about",
        fields: vec![
            cli_field("mode", CliSpec::Long),
            cli_field(
                "second",
                CliSpec::Positional {
                    index: 2,
                    last: false,
                },
            ),
            cli_field(
                "first",
                CliSpec::Positional {
                    index: 1,
                    last: false,
                },
            ),
        ],
        subcommands: Vec::new(),
        behaviour: None,
    });

    let context = bridge_ir_to_agent_context(&metadata, "demo_pkg", None).expect("bridge succeeds");
    let command = context
        .commands
        .first()
        .expect("the root command should be generated");
    let inputs = &command.inputs;
    let order: Vec<_> = inputs.iter().map(|input| input.name.as_str()).collect();
    assert_eq!(
        order,
        ["first", "second", "mode"],
        "operands should lead in index order, followed by named flags"
    );
    let first = inputs.first().expect("the first operand should be present");
    let flag = inputs
        .get(2)
        .expect("the named flag should follow the operands");
    assert_eq!(
        first.positional,
        Some(1),
        "the operand should carry its one-based index"
    );
    assert_eq!(
        first.value_name.as_deref(),
        Some("FIRST"),
        "the operand should carry its value name"
    );
    assert_eq!(
        flag.positional, None,
        "a named flag should not carry a positional index"
    );
}

#[test]
fn a_short_only_flag_carries_its_short_spelling() {
    let metadata = doc(DocSpec {
        app_name: "demo",
        bin_name: Some("demo-bin"),
        about_id: "root.about",
        fields: vec![cli_field("output", CliSpec::Short('o'))],
        subcommands: Vec::new(),
        behaviour: None,
    });

    let context = bridge_ir_to_agent_context(&metadata, "demo_pkg", None).expect("bridge succeeds");
    let input = context
        .commands
        .first()
        .and_then(|command| command.inputs.first())
        .expect("the flag should be projected");
    assert_eq!(input.long, None, "a short-only flag has no long spelling");
    assert_eq!(
        input.short,
        Some('o'),
        "the short spelling must reach the agent"
    );
}

#[test]
fn a_last_operand_carries_the_delimiter_requirement() {
    let metadata = doc(DocSpec {
        app_name: "demo",
        bin_name: Some("demo-bin"),
        about_id: "root.about",
        fields: vec![cli_field(
            "tail",
            CliSpec::Positional {
                index: 1,
                last: true,
            },
        )],
        subcommands: Vec::new(),
        behaviour: None,
    });

    let context = bridge_ir_to_agent_context(&metadata, "demo_pkg", None).expect("bridge succeeds");
    let input = context
        .commands
        .first()
        .and_then(|command| command.inputs.first())
        .expect("the operand should be projected");
    assert!(input.last, "a last operand must require the -- delimiter");
}
