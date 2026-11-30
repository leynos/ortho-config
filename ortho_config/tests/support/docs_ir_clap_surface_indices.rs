//! Index-accounting regressions for clap-declared command surfaces.

use anyhow::{Result, anyhow, ensure};
use ortho_config::docs::OrthoConfigDocs;

use super::fixtures::{
    ContainerDeclaredArgs, FlattenedOperandArgs, GlobalArgs, PartlyDeclaredArgs, PlainConfig,
    RawIndexArgs, RawSpellingArgs, SelectorOnlyArgs, UnreadableArgs, UnreadableOperandArgs,
    UnreadableOptionArgs,
};
use super::helpers::{clap_positional_index, ensure_positional, field};

#[test]
fn an_inherited_global_field_has_no_cli_metadata() -> Result<()> {
    let metadata = GlobalArgs::get_doc_metadata();
    ensure!(
        field(&metadata, "verbose")?.cli.is_none(),
        "a from_global field owns no field-local CLI metadata"
    );
    ensure_positional(field(&metadata, "input")?, 1, "INPUT")?;
    Ok(())
}

#[test]
fn an_unreadable_declaration_does_not_advertise_a_generated_flag() -> Result<()> {
    let metadata = UnreadableArgs::get_doc_metadata();
    ensure!(
        field(&metadata, "proposal")?.cli.is_none(),
        "a clap declaration the derive cannot read must not fall back to an invented flag"
    );
    Ok(())
}

#[test]
fn an_undeclared_operand_receives_claps_positional_index() -> Result<()> {
    let metadata = PartlyDeclaredArgs::get_doc_metadata();

    ensure_positional(field(&metadata, "source")?, 1, "SOURCE")?;
    ensure_positional(field(&metadata, "second")?, 2, "SECOND")?;
    let verbose = field(&metadata, "verbose")?;
    let verbose_cli = verbose
        .cli
        .as_ref()
        .ok_or_else(|| anyhow!("verbose should have CLI metadata"))?;
    ensure!(
        verbose_cli.long.as_deref() == Some("verbose") && verbose_cli.positional.is_none(),
        "a declared switch should stay a named flag, got {verbose_cli:?}"
    );
    Ok(())
}

#[test]
fn unreadable_declarations_do_not_shift_clap_indices() -> Result<()> {
    let operand_metadata = UnreadableOperandArgs::get_doc_metadata();
    ensure!(
        field(&operand_metadata, "proposal")?.cli.is_none(),
        "an unreadable operand publishes no CLI metadata"
    );
    ensure_positional(field(&operand_metadata, "second")?, 2, "SECOND")?;
    ensure!(
        clap_positional_index::<UnreadableOperandArgs>("second") == Some(2),
        "clap should place the declared operand at index 2"
    );

    let option_metadata = UnreadableOptionArgs::get_doc_metadata();
    ensure!(
        field(&option_metadata, "check")?.cli.is_none(),
        "an unreadable option publishes no CLI metadata"
    );
    ensure_positional(field(&option_metadata, "input")?, 1, "INPUT")?;
    ensure!(
        clap_positional_index::<UnreadableOptionArgs>("input") == Some(1),
        "a named option should not consume a positional index"
    );
    Ok(())
}

/// One fixture whose unreadable declaration must leave clap's numbering alone.
#[derive(Clone, Copy)]
struct UnreadableIndexCase<'a> {
    /// Fixture type name, used to identify a failing case.
    fixture: &'a str,
    /// Field whose declaration the derive cannot read.
    unreadable: &'a str,
    /// Later operand that still receives clap's implicit index.
    operand: &'a str,
    /// Index clap assigns the operand.
    index: u16,
    /// Why clap assigns that index.
    clap_reason: &'a str,
}

/// Asserts an unreadable declaration publishes no CLI metadata and leaves a
/// later operand at clap's implicit index.
fn ensure_unreadable_declaration_keeps_clap_index<C: OrthoConfigDocs + clap::CommandFactory>(
    case: UnreadableIndexCase<'_>,
) -> Result<()> {
    let metadata = C::get_doc_metadata();
    ensure!(
        field(&metadata, case.unreadable)?.cli.is_none(),
        "{}: an unreadable declaration must not publish CLI metadata",
        case.fixture
    );
    ensure_positional(
        field(&metadata, case.operand)?,
        case.index,
        &case.operand.to_uppercase(),
    )?;
    ensure!(
        clap_positional_index::<C>(case.operand) == Some(case.index),
        "{}: {}",
        case.fixture,
        case.clap_reason
    );
    Ok(())
}

#[test]
fn unreadable_spellings_and_indices_keep_claps_implicit_indices() -> Result<()> {
    ensure_unreadable_declaration_keeps_clap_index::<RawSpellingArgs>(UnreadableIndexCase {
        fixture: "RawSpellingArgs",
        unreadable: "check",
        operand: "input",
        index: 1,
        clap_reason: "a named option should not consume a positional index",
    })?;
    ensure_unreadable_declaration_keeps_clap_index::<RawIndexArgs>(UnreadableIndexCase {
        fixture: "RawIndexArgs",
        unreadable: "first",
        operand: "second",
        index: 1,
        clap_reason: "clap does not advance its counter for an indexed operand",
    })
}

#[test]
fn an_operand_after_a_flattened_child_publishes_no_index() -> Result<()> {
    let metadata = FlattenedOperandArgs::get_doc_metadata();

    ensure!(
        field(&metadata, "input")?.cli.is_none(),
        "an implicit index after a flattened child is a guess"
    );
    ensure!(
        clap_positional_index::<FlattenedOperandArgs>("input") == Some(2),
        "clap numbers the parent operand after the child's operand"
    );
    Ok(())
}

#[test]
fn a_subcommand_selector_marks_the_struct_as_a_clap_command() -> Result<()> {
    let metadata = SelectorOnlyArgs::get_doc_metadata();

    ensure_positional(field(&metadata, "target")?, 1, "TARGET")?;
    ensure!(
        clap_positional_index::<SelectorOnlyArgs>("target") == Some(1),
        "clap should place the sibling operand at index 1"
    );
    Ok(())
}

#[test]
fn a_container_clap_helper_marks_the_struct_as_a_clap_command() -> Result<()> {
    let metadata = ContainerDeclaredArgs::get_doc_metadata();

    ensure_positional(field(&metadata, "proposal")?, 1, "PROPOSAL")?;
    ensure!(
        clap_positional_index::<ContainerDeclaredArgs>("proposal") == Some(1),
        "clap should place the sibling operand at index 1"
    );
    Ok(())
}

#[test]
fn a_configuration_only_struct_keeps_the_generated_flag() -> Result<()> {
    let metadata = PlainConfig::get_doc_metadata();
    let host = field(&metadata, "host")?;
    let cli = host
        .cli
        .as_ref()
        .ok_or_else(|| anyhow!("host should have CLI metadata"))?;

    ensure!(
        cli.long.as_deref() == Some("host") && cli.positional.is_none(),
        "a struct with no clap helper keeps the generated flag, got {cli:?}"
    );
    Ok(())
}
