//! Shared helpers for the clap documentation-surface regressions.

use anyhow::{Result, anyhow, ensure};
use ortho_config::docs::{DocMetadata, FieldMetadata, PositionalMetadata};

/// Returns one field's metadata by name.
pub(super) fn field<'a>(metadata: &'a DocMetadata, name: &str) -> Result<&'a FieldMetadata> {
    metadata
        .fields
        .iter()
        .find(|field| field.name == name)
        .ok_or_else(|| anyhow!("missing field {name}"))
}

/// Asserts a field looks like a positional operand at the expected index.
pub(super) fn ensure_positional(field: &FieldMetadata, index: u16, value_name: &str) -> Result<()> {
    let cli = field
        .cli
        .as_ref()
        .ok_or_else(|| anyhow!("{} should have CLI metadata", field.name))?;
    ensure!(
        cli.long.is_none(),
        "{} must not advertise a long flag, got {:?}",
        field.name,
        cli.long
    );
    ensure!(
        cli.short.is_none(),
        "{} must not advertise a short flag, got {:?}",
        field.name,
        cli.short
    );
    ensure!(
        cli.value_name.as_deref() == Some(value_name),
        "{} should carry value name {value_name}, got {:?}",
        field.name,
        cli.value_name
    );
    ensure!(
        cli.positional == Some(PositionalMetadata::new(index)),
        "{} should be positional at index {index}, got {:?}",
        field.name,
        cli.positional
    );
    Ok(())
}

/// Returns the index clap assigns to an argument id after building the command.
pub(super) fn clap_positional_index<T: clap::CommandFactory>(id: &str) -> Option<u16> {
    let mut command = T::command();
    command.build();
    command
        .get_arguments()
        .find(|argument| argument.get_id() == id)
        .and_then(clap::Arg::get_index)
        .and_then(|index| u16::try_from(index).ok())
}

/// Reports whether clap marks an argument as consuming trailing input.
pub(super) fn clap_is_trailing_var_arg<T: clap::CommandFactory>(id: &str) -> bool {
    let mut command = T::command();
    command.build();
    command
        .get_arguments()
        .find(|argument| argument.get_id() == id)
        .is_some_and(clap::Arg::is_trailing_var_arg_set)
}
