//! Field-surface regressions for clap-declared command metadata.

use anyhow::{Result, anyhow, ensure};
use ortho_config::docs::{OrthoConfigDocs as _, OrthoConfigSubcommandDocs as _};

use super::fixtures::{
    HostArgs, PurgeArgs, SkippedArgs, SnakeCaseArgs, UnnamedArgs, UnnamedCommands, ValidateArgs,
};
use super::helpers::field;

#[test]
fn a_path_mount_keeps_the_payload_namespace() -> Result<()> {
    let command_path = [String::from("root"), String::from("shown")];
    let metadata = ValidateArgs::get_doc_metadata_for_path(&command_path);

    ensure!(
        metadata.about_id == "root-shown-about",
        "localization identifiers should follow the supplied path, got {}",
        metadata.about_id
    );
    ensure!(
        field(&metadata, "proposal")?
            .env
            .as_ref()
            .map(|env| env.var_name.as_str())
            == Some("SPLITTERS_CMDS_VALIDATE_PROPOSAL"),
        "the merge namespace should follow the payload command name"
    );
    ensure!(
        field(&metadata, "check")?
            .file
            .as_ref()
            .map(|file| file.key_path.as_str())
            == Some("cmds.validate.check"),
        "the file key should follow the payload command name"
    );

    let unnamed_path = [String::from("root"), String::from("shown")];
    let unnamed = UnnamedArgs::get_doc_metadata_for_path(&unnamed_path);
    ensure!(
        field(&unnamed, "token")?
            .env
            .as_ref()
            .map(|env| env.var_name.as_str())
            == Some("SPLITTERS_CMDS_ORTHO_CONFIG_TOKEN"),
        "a Parser payload should project its package-name command at any mount"
    );
    Ok(())
}

#[test]
fn a_parser_payload_without_a_name_uses_claps_package_default() -> Result<()> {
    let mut metadata = UnnamedCommands::get_subcommand_doc_metadata();
    ensure!(
        metadata.len() == 1,
        "expected one subcommand node, got {}",
        metadata.len()
    );
    let run = metadata.remove(0);
    ensure!(
        run.app_name == "run",
        "the enum label should remain the application name, got {:?}",
        run.app_name
    );

    let token = field(&run, "token")?;
    ensure!(
        token.env.as_ref().map(|env| env.var_name.as_str())
            == Some("SPLITTERS_CMDS_ORTHO_CONFIG_TOKEN"),
        "the merge reads clap's package-name command name, got {:?}",
        token.env
    );
    ensure!(
        token.file.as_ref().map(|file| file.key_path.as_str()) == Some("cmds.ortho_config.token"),
        "the file key should follow the same command name, got {:?}",
        token.file
    );
    Ok(())
}

#[test]
fn container_casing_reaches_derived_flags() -> Result<()> {
    let metadata = SnakeCaseArgs::get_doc_metadata();
    let field = field(&metadata, "output_file")?;
    let cli = field
        .cli
        .as_ref()
        .ok_or_else(|| anyhow!("output_file should have CLI metadata"))?;
    ensure!(
        cli.long.as_deref() == Some("output_file"),
        "rename_all = \"snake_case\" should keep the underscore, got {:?}",
        cli.long
    );
    Ok(())
}

#[test]
fn a_serde_default_does_not_relax_clap_requiredness() -> Result<()> {
    let metadata = HostArgs::get_doc_metadata();
    ensure!(
        field(&metadata, "host")?.required,
        "a value-taking clap argument with no clap default must stay required"
    );
    Ok(())
}

#[test]
fn a_skipped_clap_field_keeps_configuration_requiredness() -> Result<()> {
    let metadata = SkippedArgs::get_doc_metadata();
    let internal = field(&metadata, "internal")?;
    ensure!(
        internal.cli.is_none(),
        "a skipped clap field should have no CLI metadata"
    );
    ensure!(
        !internal.required,
        "a skipped clap field should fall back to configuration requiredness"
    );
    Ok(())
}

#[test]
fn a_bool_flag_is_a_switch_without_an_invented_short() -> Result<()> {
    let metadata = PurgeArgs::get_doc_metadata();
    let force = field(&metadata, "force")?;
    let cli = force
        .cli
        .as_ref()
        .ok_or_else(|| anyhow!("force should have CLI metadata"))?;

    ensure!(
        cli.long.as_deref() == Some("force"),
        "force should keep its long flag, got {:?}",
        cli.long
    );
    ensure!(
        cli.short.is_none(),
        "force must not invent a short flag, got {:?}",
        cli.short
    );
    ensure!(
        !cli.takes_value,
        "a clap bool flag is a switch, not an optional-value flag"
    );
    ensure!(
        !cli.value_optional,
        "a switch must not mark a value optional"
    );
    ensure!(
        cli.possible_values.is_empty(),
        "a switch has no possible values, got {:?}",
        cli.possible_values
    );
    ensure!(cli.positional.is_none(), "a switch is not positional");
    Ok(())
}
