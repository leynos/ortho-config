//! Index-accounting regressions for clap-declared command surfaces.

use anyhow::{Result, anyhow, ensure};
use ortho_config::docs::OrthoConfigDocs;

use super::fixtures::{
    ContainerDeclaredArgs, ExpressionTrailingVarArgArgs, FlattenedOperandArgs, GlobalArgs,
    HiddenTrailingVarArgArgs, IndexResetArgs, PartlyDeclaredArgs, PlainConfig, RawIndexArgs,
    RawSpellingArgs, ResetLongArgs, ResetShortArgs, ResettablePathArgs, SelectorOnlyArgs,
    TrailingVarArgArgs, UnreadableArgs, UnreadableOperandArgs, UnreadableOptionArgs,
};
use super::helpers::{clap_is_trailing_var_arg, clap_positional_index, ensure_positional, field};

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

#[test]
fn unreadable_index_and_spelling_shapes_suppress_later_indices() -> Result<()> {
    // An index expression may name an index or reset the counter, so the
    // derive publishes no metadata for it and suppresses the later implicit
    // index rather than guessing it. clap still numbers the later operand.
    let index_metadata = RawIndexArgs::get_doc_metadata();
    ensure!(
        field(&index_metadata, "first")?.cli.is_none(),
        "an unreadable index publishes no CLI metadata"
    );
    ensure!(
        field(&index_metadata, "second")?.cli.is_none(),
        "an implicit index after a possibly resettable index is a guess"
    );
    ensure!(
        clap_positional_index::<RawIndexArgs>("second") == Some(1),
        "clap does not advance its counter for an indexed operand"
    );

    // A path spelling may be `Some(value)` or a `None` reset, so the derive
    // cannot know whether the field occupies a positional index. It publishes
    // no metadata for either operand rather than guessing the later index.
    let spelling_metadata = RawSpellingArgs::get_doc_metadata();
    ensure!(
        field(&spelling_metadata, "check")?.cli.is_none(),
        "an unreadable spelling publishes no CLI metadata"
    );
    ensure!(
        field(&spelling_metadata, "input")?.cli.is_none(),
        "an implicit index after a possibly resettable spelling is a guess"
    );
    ensure!(
        clap_positional_index::<RawSpellingArgs>("input") == Some(1),
        "clap still numbers the later operand at its implicit index"
    );
    Ok(())
}

#[test]
fn a_reset_spelling_restores_the_operand_and_its_index() -> Result<()> {
    let long_metadata = ResetLongArgs::get_doc_metadata();
    ensure_positional(field(&long_metadata, "first")?, 1, "FIRST")?;
    ensure_positional(field(&long_metadata, "second")?, 2, "SECOND")?;
    ensure!(
        clap_positional_index::<ResetLongArgs>("first") == Some(1)
            && clap_positional_index::<ResetLongArgs>("second") == Some(2),
        "clap should number the reset operand at 1 and its sibling at 2"
    );

    let short_metadata = ResetShortArgs::get_doc_metadata();
    ensure_positional(field(&short_metadata, "first")?, 1, "FIRST")?;
    ensure_positional(field(&short_metadata, "second")?, 2, "SECOND")?;
    ensure!(
        clap_positional_index::<ResetShortArgs>("first") == Some(1)
            && clap_positional_index::<ResetShortArgs>("second") == Some(2),
        "clap should number the reset short operand at 1 and its sibling at 2"
    );
    Ok(())
}

#[test]
fn an_unreadable_path_spelling_publishes_no_index() -> Result<()> {
    let metadata = ResettablePathArgs::get_doc_metadata();

    ensure!(
        field(&metadata, "first")?.cli.is_none(),
        "a path spelling publishes no CLI metadata"
    );
    ensure!(
        field(&metadata, "second")?.cli.is_none(),
        "a later implicit index after a possibly resettable path is a guess"
    );
    ensure!(
        clap_positional_index::<ResettablePathArgs>("first") == Some(1)
            && clap_positional_index::<ResettablePathArgs>("second") == Some(2),
        "clap treats a `None` path as a reset and numbers both operands"
    );
    Ok(())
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

#[test]
fn a_literal_index_reset_keeps_claps_counter() -> Result<()> {
    let metadata = IndexResetArgs::get_doc_metadata();
    ensure_positional(field(&metadata, "first")?, 1, "FIRST")?;
    ensure_positional(field(&metadata, "second")?, 2, "SECOND")?;
    ensure!(
        clap_positional_index::<IndexResetArgs>("first") == Some(1)
            && clap_positional_index::<IndexResetArgs>("second") == Some(2),
        "clap should number the reset operand at 1 and its sibling at 2"
    );
    Ok(())
}

#[test]
fn a_container_trailing_var_arg_marks_the_highest_operand() -> Result<()> {
    let metadata = TrailingVarArgArgs::get_doc_metadata();
    let args = field(&metadata, "args")?;
    let cli = args
        .cli
        .as_ref()
        .ok_or_else(|| anyhow!("args should have CLI metadata"))?;
    let positional = cli
        .positional
        .as_ref()
        .ok_or_else(|| anyhow!("args should be a positional operand"))?;
    ensure!(
        positional.var_arg,
        "the container's trailing_var_arg makes the last operand greedy"
    );
    ensure!(
        clap_positional_index::<TrailingVarArgArgs>("args") == Some(1),
        "clap should keep the greedy operand at index 1"
    );
    Ok(())
}

#[test]
fn an_expression_trailing_var_arg_marks_the_highest_operand() -> Result<()> {
    let metadata = ExpressionTrailingVarArgArgs::get_doc_metadata();
    let args = field(&metadata, "args")?;
    let positional = args
        .cli
        .as_ref()
        .and_then(|cli| cli.positional.as_ref())
        .ok_or_else(|| anyhow!("args should be a positional operand"))?;
    ensure!(
        positional.var_arg,
        "the generated metadata should evaluate the container expression"
    );
    ensure!(
        clap_is_trailing_var_arg::<ExpressionTrailingVarArgArgs>("args"),
        "clap should mark the last operand greedy"
    );
    Ok(())
}

#[test]
fn an_unreadable_greedy_operand_is_not_attributed_to_a_published_one() -> Result<()> {
    let metadata = HiddenTrailingVarArgArgs::get_doc_metadata();
    ensure!(
        field(&metadata, "other")?.cli.is_none(),
        "the unreadable operand publishes no CLI metadata"
    );
    let args = field(&metadata, "args")?;
    let positional = args
        .cli
        .as_ref()
        .and_then(|cli| cli.positional.as_ref())
        .ok_or_else(|| anyhow!("args should be a positional operand"))?;
    ensure!(
        !positional.var_arg,
        "clap gives the setting to the unreadable operand, not to args"
    );
    ensure!(
        clap_is_trailing_var_arg::<HiddenTrailingVarArgArgs>("other"),
        "clap should mark the unreadable operand greedy"
    );
    ensure!(
        !clap_is_trailing_var_arg::<HiddenTrailingVarArgArgs>("args"),
        "clap should not mark the published operand greedy"
    );
    Ok(())
}
