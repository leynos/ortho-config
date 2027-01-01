//! Agent-context coverage for positional invocation details.
//!
//! Operand order is part of a command's invocation contract, so the bridge
//! carries the one-based index and the value name and lists operands ahead of
//! named flags. Closed value lists and repeatability also remain separate
//! parts of the IR and agent-context invocation contracts.

use rstest::rstest;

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

/// Only the IR retains repetition when a list projects to an agent enum.
#[rstest]
#[case::ir_2_0("2.0", &[], "list")]
#[case::ir_2_1("2.1", &[], "list")]
#[case::ir_2_2("2.2", &["json", "yaml"], "enum")]
fn repeated_choices_keep_repeatability_in_ir(
    #[case] version: &str,
    #[case] choices: &[&str],
    #[case] expected_type: &str,
) {
    use googletest::prelude::{assert_that, eq, len};

    let mut field = cli_field("format", CliSpec::Long);
    field.value = Some(ValueType::List {
        of: Box::new(ValueType::Custom {
            name: "Format".to_owned(),
        }),
    });
    let cli = field.cli.as_mut().expect("format CLI exists");
    cli.multiple = true;
    cli.possible_values = choices.iter().map(|value| (*value).to_owned()).collect();
    let mut metadata = doc(DocSpec {
        app_name: "demo",
        bin_name: Some("demo-bin"),
        about_id: "root.about",
        fields: vec![field],
        subcommands: Vec::new(),
        behaviour: None,
    });
    metadata.ir_version = version.to_owned();
    let wire = serde_json::to_value(&metadata).expect("IR serializes");
    assert_eq!(
        wire.pointer("/fields/0/cli/multiple")
            .and_then(serde_json::Value::as_bool),
        Some(true),
        "IR retains repetition"
    );
    let decoded = serde_json::from_value(wire).expect("IR deserializes");
    let context = bridge_ir_to_agent_context(&decoded, "demo_pkg", None).expect("bridge succeeds");
    let command = context.commands.first().expect("root command exists");
    assert_that!(command.inputs, len(eq(1)));
    let input = command.inputs.first().expect("format input exists");
    pretty_assertions::assert_eq!(
        input.value_type.as_deref(),
        Some(expected_type),
        "IR {version} projection"
    );
    assert_eq!(input.enum_values, choices, "IR {version} preserves choices");
    assert_eq!(
        context.schema_version, "1",
        "agent schema remains unchanged"
    );
    let encoded = serde_json::to_value(input).expect("input serializes");
    assert!(
        encoded.get("multiple").is_none(),
        "agent input omits repeatability"
    );
}

/// Older agent inputs without choices must decode to an empty list.
#[test]
fn missing_legacy_agent_enum_values_default_to_empty() {
    let legacy = serde_json::json!({"name": "format", "long": "format"});
    let input: ortho_config::AgentInput = serde_json::from_value(legacy)
        .expect("legacy agent input without enum_values deserializes");

    assert!(
        input.enum_values.is_empty(),
        "missing enum_values default to empty"
    );
}
