//! Property coverage for SYNOPSIS ordering.
//!
//! Generated operand and flag sets exercise every group the renderer
//! distinguishes: ordinary positionals by index, named flags in declaration
//! order, greedy var-arg operands, and `last` operands after the `--`
//! delimiter. The delimiter is mandatory exactly when one of those operands is
//! required.

use proptest::prelude::*;

use super::synopsis_section;
use crate::ir::{LocalizedFieldMetadata, LocalizedHeadings};
use crate::schema::{CliMetadata, PositionalMetadata, ValueType};

/// One generated positional operand.
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag records an independent clap positional property."
)]
#[derive(Debug, Clone, Copy)]
struct Operand {
    /// Declared one-based index.
    index: u16,
    /// Whether the operand requires the `--` delimiter.
    last: bool,
    /// Whether the operand consumes the remaining arguments.
    var_arg: bool,
    /// Whether the operand accepts several values.
    variadic: bool,
    /// Whether the operand is required.
    required: bool,
}

fn operand_spec() -> impl Strategy<Value = Operand> {
    (
        1u16..=5,
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(|(index, last, var_arg, variadic, required)| Operand {
            index,
            last,
            var_arg,
            variadic,
            required,
        })
}

/// Builds one positional field with a stable value name.
fn operand_field(position: usize, spec: Operand) -> LocalizedFieldMetadata {
    LocalizedFieldMetadata {
        name: format!("operand_{position}"),
        help: String::new(),
        long_help: None,
        value: Some(ValueType::String),
        default: None,
        required: spec.required,
        deprecated: None,
        cli: Some(CliMetadata {
            long: None,
            short: None,
            value_name: Some(format!("OP{position}")),
            multiple: false,
            takes_value: true,
            value_optional: false,
            possible_values: Vec::new(),
            hide_in_help: false,
            positional: Some(
                PositionalMetadata::new(spec.index)
                    .with_variadic(spec.variadic)
                    .with_var_arg(spec.var_arg)
                    .with_last(spec.last),
            ),
        }),
        env: None,
        file: None,
        examples: Vec::new(),
        links: Vec::new(),
        notes: Vec::new(),
    }
}

/// Builds one named flag field with a stable long spelling.
fn flag_field(position: usize, required: bool) -> LocalizedFieldMetadata {
    LocalizedFieldMetadata {
        name: format!("flag_{position}"),
        help: String::new(),
        long_help: None,
        value: Some(ValueType::String),
        default: None,
        required,
        deprecated: None,
        cli: Some(CliMetadata {
            long: Some(format!("FLAG{position}")),
            short: None,
            value_name: Some(String::from("VALUE")),
            multiple: false,
            takes_value: true,
            value_optional: false,
            possible_values: Vec::new(),
            hide_in_help: false,
            positional: None,
        }),
        env: None,
        file: None,
        examples: Vec::new(),
        links: Vec::new(),
        notes: Vec::new(),
    }
}

/// Builds the standard section headings.
fn headings() -> LocalizedHeadings {
    LocalizedHeadings {
        name: String::from("NAME"),
        synopsis: String::from("SYNOPSIS"),
        description: String::from("DESCRIPTION"),
        options: String::from("OPTIONS"),
        environment: String::from("ENVIRONMENT"),
        files: String::from("FILES"),
        precedence: String::from("PRECEDENCE"),
        exit_status: String::from("EXIT STATUS"),
        examples: String::from("EXAMPLES"),
        see_also: String::from("SEE ALSO"),
        commands: String::from("COMMANDS"),
    }
}

#[test]
fn a_control_only_placeholder_falls_back_to_the_value_type() {
    let mut field = operand_field(
        0,
        Operand {
            index: 1,
            last: false,
            var_arg: false,
            variadic: false,
            required: true,
        },
    );
    if let Some(cli) = field.cli.as_mut() {
        cli.value_name = Some(String::from("\u{7}"));
    }

    let output = synopsis_section(&headings(), "demo", None, &[field]);
    assert!(
        output.contains("STRING"),
        "a control-only placeholder should fall back to the value type: {output}"
    );
    assert!(
        !output.contains("\\fI\\fR"),
        "the synopsis must not render an empty placeholder: {output}"
    );
}

proptest! {
    #[test]
    fn synopsis_orders_operand_groups_and_flags(
        operands in prop::collection::vec(operand_spec(), 1..=5),
        flags in prop::collection::vec(any::<bool>(), 0..=3),
    ) {
        let mut fields: Vec<_> = operands
            .iter()
            .enumerate()
            .map(|(position, spec)| operand_field(position, *spec))
            .collect();
        fields.extend(
            flags
                .iter()
                .enumerate()
                .map(|(position, required)| flag_field(position, *required)),
        );
        let output = synopsis_section(&headings(), "demo", None, &fields);

        let mut expected: Vec<String> = Vec::new();
        let mut leading: Vec<(usize, Operand)> = operands
            .iter()
            .enumerate()
            .filter(|(_, spec)| !spec.last && !spec.var_arg)
            .map(|(position, spec)| (position, *spec))
            .collect();
        leading.sort_by_key(|(_, spec)| spec.index);
        expected.extend(leading.iter().map(|(position, _)| format!("OP{position}")));
        expected.extend((0..flags.len()).map(|position| format!("FLAG{position}")));
        let mut var_args: Vec<(usize, Operand)> = operands
            .iter()
            .enumerate()
            .filter(|(_, spec)| spec.var_arg && !spec.last)
            .map(|(position, spec)| (position, *spec))
            .collect();
        var_args.sort_by_key(|(_, spec)| spec.index);
        expected.extend(var_args.iter().map(|(position, _)| format!("OP{position}")));
        let mut last: Vec<(usize, Operand)> = operands
            .iter()
            .enumerate()
            .filter(|(_, spec)| spec.last)
            .map(|(position, spec)| (position, *spec))
            .collect();
        last.sort_by_key(|(_, spec)| spec.index);
        expected.extend(last.iter().map(|(position, _)| format!("OP{position}")));

        let mut cursor = 0usize;
        for token in &expected {
            let rest = output
                .get(cursor..)
                .expect("a previous match leaves the cursor on a char boundary");
            let offset = rest
                .find(token)
                .unwrap_or_else(|| panic!("missing {token} after byte {cursor} in:\n{output}"));
            cursor += offset + token.len();
        }

        if !last.is_empty() {
            let delimiter = output
                .find("\\-\\-")
                .expect("last operands need the -- delimiter");
            for (position, _) in &last {
                let found = output
                    .find(&format!("OP{position}"))
                    .expect("the last operand should render");
                prop_assert!(found > delimiter);
            }
            if last.iter().any(|(_, spec)| spec.required) {
                prop_assert!(
                    output.contains("\\-\\-\n"),
                    "a required last operand makes the delimiter mandatory"
                );
            } else {
                prop_assert!(
                    output.contains("[\\-\\- "),
                    "an optional delimiter must be bracketed"
                );
            }
        }
    }
}
