//! Metadata-wide regressions for clap-declared command surfaces.

use anyhow::{Result, anyhow, ensure};
use ortho_config::OrthoConfigLocalization;
use ortho_config::docs::{OrthoConfigDocs as _, OrthoConfigSubcommandDocs as _};

use super::fixtures::{Commands, ValidateArgs};
use super::helpers::{ensure_positional, field};

#[test]
fn standalone_metadata_describes_clap_positionals_and_value_names() -> Result<()> {
    let metadata = ValidateArgs::get_doc_metadata();

    ensure_positional(field(&metadata, "proposal")?, 1, "PROPOSAL")?;

    let check = field(&metadata, "check")?;
    let check_cli = check
        .cli
        .as_ref()
        .ok_or_else(|| anyhow!("check should have CLI metadata"))?;
    ensure!(
        check_cli.long.as_deref() == Some("check"),
        "check should keep its clap long flag, got {:?}",
        check_cli.long
    );
    ensure!(
        check_cli.short.is_none(),
        "check must not invent a short flag, got {:?}",
        check_cli.short
    );
    ensure!(
        check_cli.value_name.as_deref() == Some("COMMAND"),
        "check should keep the declared value name, got {:?}",
        check_cli.value_name
    );
    ensure!(
        check_cli.positional.is_none(),
        "check should not be positional, got {:?}",
        check_cli.positional
    );

    ensure!(
        field(&metadata, "proposal")?
            .env
            .as_ref()
            .map(|env| env.var_name.as_str())
            == Some("SPLITTERS_PROPOSAL"),
        "standalone metadata keeps the root environment name"
    );
    ensure!(
        field(&metadata, "check")?
            .file
            .as_ref()
            .map(|file| file.key_path.as_str())
            == Some("check"),
        "standalone metadata keeps the root file key"
    );
    ensure!(
        metadata.about_id == ValidateArgs::ABOUT_ID,
        "standalone about_id should equal ABOUT_ID: {} != {}",
        metadata.about_id,
        ValidateArgs::ABOUT_ID
    );
    Ok(())
}

#[test]
fn subcommand_metadata_uses_merge_namespaces_and_declared_base() -> Result<()> {
    let mut metadata = Commands::get_subcommand_doc_metadata();
    ensure!(
        metadata.len() == 1,
        "expected one subcommand node, got {}",
        metadata.len()
    );
    let validate = metadata.remove(0);

    ensure!(
        validate.app_name == "validate",
        "expected the clap label as the application name, got {:?}",
        validate.app_name
    );
    ensure!(
        validate.about_id == ValidateArgs::ABOUT_ID,
        "subcommand about_id should equal ABOUT_ID: {} != {}",
        validate.about_id,
        ValidateArgs::ABOUT_ID
    );

    let proposal = field(&validate, "proposal")?;
    ensure_positional(proposal, 1, "PROPOSAL")?;
    ensure!(
        proposal.env.as_ref().map(|env| env.var_name.as_str())
            == Some("SPLITTERS_CMDS_VALIDATE_PROPOSAL"),
        "expected the subcommand environment name, got {:?}",
        proposal.env
    );
    ensure!(
        proposal.file.as_ref().map(|file| file.key_path.as_str()) == Some("cmds.validate.proposal"),
        "expected the subcommand file key, got {:?}",
        proposal.file
    );

    let check = field(&validate, "check")?;
    ensure!(
        check.env.as_ref().map(|env| env.var_name.as_str())
            == Some("SPLITTERS_CMDS_VALIDATE_CHECK"),
        "expected the subcommand environment name, got {:?}",
        check.env
    );
    ensure!(
        check.file.as_ref().map(|file| file.key_path.as_str()) == Some("cmds.validate.check"),
        "expected the subcommand file key, got {:?}",
        check.file
    );

    for name in ["proposal", "check"] {
        let declared = ValidateArgs::ARG_IDS
            .iter()
            .find(|arg| arg.name == name)
            .ok_or_else(|| anyhow!("missing ARG_IDS entry for {name}"))?;
        let documented = field(&validate, name)?;
        ensure!(
            documented.help_id == declared.help_id,
            "{name} help_id should agree with ARG_IDS: {} != {}",
            documented.help_id,
            declared.help_id
        );
        ensure!(
            documented.long_help_id.as_deref() == Some(declared.long_help_id),
            "{name} long_help_id should agree with ARG_IDS"
        );
    }
    Ok(())
}

#[test]
fn a_parent_path_rebases_identifiers_but_keeps_subcommand_namespaces() -> Result<()> {
    let parent_path = [String::from("root")];
    let mut metadata = Commands::get_subcommand_doc_metadata_for_path(&parent_path);
    ensure!(
        metadata.len() == 1,
        "expected one subcommand node, got {}",
        metadata.len()
    );
    let validate = metadata.remove(0);

    ensure!(
        validate.about_id == "root-validate-about",
        "a parent path should rebase the about id, got {}",
        validate.about_id
    );
    ensure!(
        field(&validate, "proposal")?
            .env
            .as_ref()
            .map(|env| env.var_name.as_str())
            == Some("SPLITTERS_CMDS_VALIDATE_PROPOSAL"),
        "a parent path must not change the subcommand environment namespace"
    );
    Ok(())
}

#[test]
fn a_subcommand_path_projects_environment_and_file_metadata() -> Result<()> {
    let command_path = [String::from("root"), String::from("validate")];
    let metadata = ValidateArgs::get_doc_metadata_for_path(&command_path);

    ensure!(
        metadata.about_id == "root-validate-about",
        "a mounted path should scope the about id, got {}",
        metadata.about_id
    );
    ensure!(
        field(&metadata, "proposal")?
            .env
            .as_ref()
            .map(|env| env.var_name.as_str())
            == Some("SPLITTERS_CMDS_VALIDATE_PROPOSAL"),
        "a mounted path should project the environment name"
    );
    ensure!(
        field(&metadata, "check")?
            .file
            .as_ref()
            .map(|file| file.key_path.as_str())
            == Some("cmds.validate.check"),
        "a mounted path should project the file key"
    );
    Ok(())
}
