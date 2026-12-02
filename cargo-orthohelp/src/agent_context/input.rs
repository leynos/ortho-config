//! Projection of IR field metadata onto agent-facing inputs.
//!
//! The bridge reports the invocable surface of a command, so not every IR field
//! becomes an input: a field hidden from help, or one that names no flag and
//! takes no value, is configuration for another source. What remains is
//! described in the agent-context vocabulary — a lowercase value type, the
//! default rendered for display, and the closed set of permitted values — which
//! is why the mapping lives here rather than beside the tree walk.

use crate::schema::{FieldMetadata, ValueType};

use super::default_display::normalize_default_display;

/// Maps CLI-visible field metadata into an agent input.
///
/// Returns `None` for fields without CLI metadata, fields hidden from help, and
/// non-positional fields with no long or short flag. Returned inputs populate
/// name, long flag, value type, required state, default display, and enum
/// values.
///
/// A positional operand is still invocable, so it is retained with
/// `long: None` and the one-based `positional` index clap assigns.
pub(super) fn build_input(field: &FieldMetadata) -> Option<ortho_config::AgentInput> {
    let cli = field.cli.as_ref()?;
    if cli.hide_in_help {
        return None;
    }
    if should_skip_non_flag_input(field) {
        warn_skipped_input(field);
        return None;
    }
    Some(ortho_config::AgentInput {
        name: field.name.clone(),
        long: cli.long.clone(),
        value_type: map_input_value_type(field),
        required: field.required,
        default: field
            .default
            .as_ref()
            .map(|default| normalize_default_display(&default.display)),
        enum_values: enum_values(field),
        positional: cli.positional.as_ref().map(|positional| positional.index),
        value_name: if cli.takes_value {
            cli.value_name.clone()
        } else {
            None
        },
        short: cli.short,
        last: cli
            .positional
            .as_ref()
            .is_some_and(|positional| positional.last),
    })
}

/// Builds the input list for one command with operands first.
///
/// Positional operands lead in clap index order; named flags follow. The
/// caller applies the final deterministic flag ordering, so this function only
/// separates the two groups. An agent therefore reads operand order directly
/// from the list rather than reconstructing it from the IR.
pub(super) fn build_inputs(meta: &crate::schema::DocMetadata) -> Vec<ortho_config::AgentInput> {
    let mut positionals: Vec<(u16, ortho_config::AgentInput)> = Vec::new();
    let mut flags = Vec::new();
    for field in &meta.fields {
        let Some(input) = build_input(field) else {
            continue;
        };
        match field.cli.as_ref().and_then(|cli| cli.positional.as_ref()) {
            Some(positional) => positionals.push((positional.index, input)),
            None => flags.push(input),
        }
    }
    positionals.sort_by_key(|(index, _)| *index);
    positionals
        .into_iter()
        .map(|(_, input)| input)
        .chain(flags)
        .collect()
}

/// Warn that a CLI-visible field has no invocable surface, so is dropped.
///
/// Kept out of [`build_input`] so that function contains a single `tracing`
/// call at most: the `log` bridge `tracing` expands into when another crate in
/// the graph enables it is branch-heavy enough to inflate a complexity score
/// measured after macro expansion, so the emission stays in a small helper.
fn warn_skipped_input(field: &FieldMetadata) {
    tracing::warn!(
        field = field.name,
        "skipping CLI input with no long or short flag that does not take a value"
    );
}

/// Returns whether a field has CLI metadata but no invocable CLI surface.
///
/// When `FieldMetadata.cli.long` and `FieldMetadata.cli.short` are both absent
/// and `takes_value` is false, the field is intended for other configuration
/// sources rather than command-line invocation.
const fn should_skip_non_flag_input(field: &FieldMetadata) -> bool {
    let Some(cli) = field.cli.as_ref() else {
        return false;
    };
    cli.long.is_none() && cli.short.is_none() && !cli.takes_value
}

/// Reports the agent-facing value type for a CLI-visible input.
///
/// An enumerated field is reported as `"enum"` whether the variants come from
/// the value type or from clap's `possible_values`, because agents act on the
/// closed value set either way. Fields with no declared value type yield
/// `None`, which the agent-context schema renders as an absent `value_type`.
fn map_input_value_type(field: &FieldMetadata) -> Option<String> {
    // Booleans advertise `true`/`false` as possible values, which would
    // otherwise be classified as an enum. Keep the boolean classification so
    // agents see a flag rather than a choice between named variants.
    if matches!(&field.value, Some(ValueType::Bool)) {
        return Some("bool".to_owned());
    }
    if matches!(&field.value, Some(ValueType::Enum { .. })) {
        return Some("enum".to_owned());
    }
    if field
        .cli
        .as_ref()
        .is_some_and(|cli| !cli.possible_values.is_empty())
    {
        return Some("enum".to_owned());
    }
    field.value.as_ref().map(map_value_type)
}

/// Renders an IR value type as the lowercase name used on the agent-context wire.
///
/// A [`ValueType::Custom`] keeps its declared name verbatim because only the
/// consumer's derive macro knows that type; every built-in maps to a fixed
/// lowercase spelling.
fn map_value_type(value: &ValueType) -> String {
    match value {
        ValueType::String => "string".to_owned(),
        ValueType::Integer { .. } => "integer".to_owned(),
        ValueType::Float { .. } => "float".to_owned(),
        ValueType::Bool => "bool".to_owned(),
        ValueType::Duration => "duration".to_owned(),
        ValueType::Path => "path".to_owned(),
        ValueType::IpAddr => "ipaddr".to_owned(),
        ValueType::Hostname => "hostname".to_owned(),
        ValueType::Url => "url".to_owned(),
        ValueType::Enum { .. } => "enum".to_owned(),
        ValueType::List { .. } => "list".to_owned(),
        ValueType::Map { .. } => "map".to_owned(),
        ValueType::Custom { name } => name.clone(),
    }
}

/// Collects the permitted values for an enumerated input.
///
/// The declared [`ValueType::Enum`] variants win; otherwise clap's
/// `possible_values` are used, so a `value_parser`-constrained string field is
/// still reported as a closed set.
///
/// A boolean yields no values. It is not a choice between named variants:
/// `value_type` already reports `bool`, and repeating the two literals as enum
/// values would hand an agent a second, differently shaped description of the
/// same input. A field that is enumerated by neither route likewise yields an
/// empty vector.
fn enum_values(field: &FieldMetadata) -> Vec<String> {
    match &field.value {
        Some(ValueType::Enum { variants }) => variants.clone(),
        Some(ValueType::Bool) => Vec::new(),
        _ => field
            .cli
            .as_ref()
            .map(|cli| cli.possible_values.clone())
            .unwrap_or_default(),
    }
}

/// Orders commands by path and each command's inputs for deterministic output.
///
/// Positional operands lead in clap index order, because a caller must supply
/// them in that order; named flags follow, sorted by name. Without the index
/// key, an agent could only infer operand order from the documentation IR.
pub(super) fn sort_commands(commands: &mut [ortho_config::AgentCommand]) {
    commands.sort_by(|left, right| left.path.cmp(&right.path));
    for command in commands {
        command.inputs.sort_by(|left, right| {
            let left_key = (left.positional.is_none(), left.positional.unwrap_or(0));
            let right_key = (right.positional.is_none(), right.positional.unwrap_or(0));
            left_key
                .cmp(&right_key)
                .then_with(|| left.name.cmp(&right.name))
        });
    }
}
