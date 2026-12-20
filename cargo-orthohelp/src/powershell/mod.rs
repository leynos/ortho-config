//! `PowerShell` help generator for `cargo-orthohelp`.

mod about;
mod maml;
mod manifest;
mod names;
#[cfg(test)]
mod test_fixtures;
mod text;
mod types;
mod wrapper;
mod writer;

pub use names::InvalidPowerShellName;
pub use types::{
    BinaryName, ExportAlias, HelpInfoUri, ModuleName, ModuleVersion, PowerShellConfig,
    PowerShellOutput,
};

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::fs_utf8::Dir;

use crate::error::OrthohelpError;
use crate::ir::LocalizedDocMetadata;

/// Capability handle and display path for writes beneath the module root.
struct GenerationPaths<'a> {
    /// Open directory used to perform capability-relative file operations.
    root_dir: &'a Dir,
    /// Module path used in returned paths and errors, preserving the
    /// caller-relative form provided by the configuration.
    module_root: &'a Utf8PathBuf,
}

/// Localized content and destination locale for one set of help artefacts.
struct LocaleWriteRequest<'a> {
    /// Metadata rendered into the locale's MAML and about-topic files.
    metadata: &'a LocalizedDocMetadata,
    /// Locale directory name; fallback content may be written as `en-US`.
    locale_name: &'a str,
}

/// Generate `PowerShell` wrapper modules and MAML help from localized metadata.
///
/// # Errors
///
/// Returns an error for invalid names before creating output, or if an
/// artefact cannot be written. Use [`PowerShellConfig::validate_names`] to
/// inspect the failed field programmatically.
///
/// # Examples
///
/// ```no_run
/// use camino::Utf8PathBuf;
/// use cargo_orthohelp::powershell::{generate, PowerShellConfig};
/// # use cargo_orthohelp::ir::LocalizedDocMetadata;
/// # fn build_doc() -> LocalizedDocMetadata { todo!() }
/// let doc = build_doc();
/// let config = PowerShellConfig {
///     out_dir: Utf8PathBuf::from("target/orthohelp"),
///     module_name: "Demo".into(),
///     module_version: "0.1.0".into(),
///     bin_name: "demo".into(),
///     export_aliases: Vec::new(),
///     should_include_common_parameters: true,
///     should_split_subcommands: false,
///     help_info_uri: None,
///     should_ensure_en_us: true,
/// };
/// generate(&[doc], &config)?;
/// # Ok::<(), cargo_orthohelp::error::OrthohelpError>(())
/// ```
pub fn generate(
    locales: &[LocalizedDocMetadata],
    config: &PowerShellConfig,
) -> Result<PowerShellOutput, OrthohelpError> {
    let root_metadata = locales
        .first()
        .ok_or_else(|| OrthohelpError::Message("no locales provided".to_owned()))?;

    config
        .validate_names(locales)
        .map_err(|error| OrthohelpError::Message(error.to_string()))?;
    let module_root = config.module_root();
    let root_dir = writer::ensure_dir(&module_root)?;
    let paths = GenerationPaths {
        root_dir: &root_dir,
        module_root: &module_root,
    };
    let mut output = PowerShellOutput::new();

    write_core_files(&paths, config, root_metadata, &mut output)?;

    let (locales_to_write, fallback_locale) = resolve_locales(locales, config.should_ensure_en_us);

    for locale in locales_to_write {
        let request = LocaleWriteRequest {
            metadata: locale,
            locale_name: &locale.locale,
        };
        write_locale_files(&paths, config, &request, &mut output)?;
    }

    if let Some(locale) = fallback_locale {
        let request = LocaleWriteRequest {
            metadata: locale,
            locale_name: "en-US",
        };
        write_locale_files(&paths, config, &request, &mut output)?;
    }

    Ok(output)
}

/// Write the locale-independent wrapper module and its `PowerShell` manifest.
///
/// These artefacts use the root metadata for command names and configuration
/// settings and are recorded in the output only after each write succeeds.
fn write_core_files(
    paths: &GenerationPaths<'_>,
    config: &PowerShellConfig,
    metadata: &LocalizedDocMetadata,
    output: &mut PowerShellOutput,
) -> Result<(), OrthohelpError> {
    let functions_to_export = build_functions_to_export(metadata, config);
    let bin_name = wrapper::BinName::new(config.bin_name.as_ref());
    let export_aliases = config
        .export_aliases
        .iter()
        .map(|alias| wrapper::Alias::new(alias.as_ref()))
        .collect::<Vec<_>>();
    let wrapper_content = wrapper::render_wrapper(
        metadata,
        &bin_name,
        &export_aliases,
        config.should_split_subcommands,
    );
    let wrapper_relative = Utf8PathBuf::from(format!("{}.psm1", config.module_name.as_ref()));
    output.add_file(write_module_file(
        paths,
        &wrapper_relative,
        &wrapper_content,
        false,
    )?);

    let manifest_content = manifest::render_manifest(&manifest::ManifestConfig {
        module_name: config.module_name.as_ref(),
        module_version: config.module_version.as_ref(),
        functions_to_export: &functions_to_export,
        aliases_to_export: &config.export_aliases,
        help_info_uri: config.help_info_uri.as_ref().map(AsRef::as_ref),
    });
    let manifest_relative = Utf8PathBuf::from(format!("{}.psd1", config.module_name.as_ref()));
    output.add_file(write_module_file(
        paths,
        &manifest_relative,
        &manifest_content,
        false,
    )?);

    Ok(())
}

/// Create a locale directory and write its MAML and about-topic help files.
///
/// The MAML file receives a UTF-8 BOM for `PowerShell` help compatibility; the
/// plain-text about topic is emitted without one.
fn write_locale_files(
    paths: &GenerationPaths<'_>,
    config: &PowerShellConfig,
    request: &LocaleWriteRequest<'_>,
    output: &mut PowerShellOutput,
) -> Result<(), OrthohelpError> {
    let locale_dir_relative = Utf8PathBuf::from(request.locale_name);
    ensure_module_subdir(paths, &locale_dir_relative)?;

    let commands = build_command_specs(request.metadata, config);
    let maml_content = maml::render_help(
        &commands,
        maml::MamlOptions {
            should_include_common_parameters: config.should_include_common_parameters,
        },
    );
    let help_relative =
        locale_dir_relative.join(format!("{}-help.xml", config.module_name.as_ref()));
    output.add_file(write_module_file(
        paths,
        &help_relative,
        &maml_content,
        true,
    )?);

    let about_content = about::render_about(request.metadata, config.module_name.as_ref());
    let about_relative =
        locale_dir_relative.join(format!("about_{}.help.txt", config.module_name.as_ref()));
    output.add_file(write_module_file(
        paths,
        &about_relative,
        &about_content,
        false,
    )?);

    Ok(())
}

/// Write one generated artefact relative to the capability-open module root.
///
/// Errors retain the full module path for diagnostics while file access stays
/// relative to the opened directory handle.
fn write_module_file(
    paths: &GenerationPaths<'_>,
    relative_path: &Utf8Path,
    content: &str,
    should_include_bom: bool,
) -> Result<Utf8PathBuf, OrthohelpError> {
    writer::write_crlf_text(
        paths.root_dir,
        &writer::WriteTarget {
            root: paths.module_root,
            relative_path,
        },
        content,
        should_include_bom,
    )
}

/// Create a module subdirectory and report failures against its full path.
fn ensure_module_subdir(
    paths: &GenerationPaths<'_>,
    relative_path: &Utf8Path,
) -> Result<(), OrthohelpError> {
    paths
        .root_dir
        .create_dir_all(relative_path)
        .map_err(|io_err| OrthohelpError::Io {
            path: paths.module_root.join(relative_path),
            source: io_err,
        })?;
    Ok(())
}

/// List the main wrapper and, when enabled, immediate subcommand wrappers.
fn build_functions_to_export(
    metadata: &LocalizedDocMetadata,
    config: &PowerShellConfig,
) -> Vec<String> {
    let mut functions = Vec::new();
    functions.push(config.bin_name.as_ref().to_owned());
    if config.should_split_subcommands {
        for (sub_name, _) in iter_subcommands(metadata) {
            functions.push(format!("{}_{}", config.bin_name, sub_name));
        }
    }
    functions
}

/// Build MAML command inputs matching the exported wrapper functions.
///
/// Subcommands remain one level deep, matching the wrapper renderer's
/// behaviour.
fn build_command_specs<'a>(
    metadata: &'a LocalizedDocMetadata,
    config: &PowerShellConfig,
) -> Vec<maml::CommandSpec<'a>> {
    let mut commands = Vec::new();
    commands.push(maml::CommandSpec {
        name: config.bin_name.as_ref().to_owned(),
        metadata,
    });
    if config.should_split_subcommands {
        for (sub_name, subcommand) in iter_subcommands(metadata) {
            commands.push(maml::CommandSpec {
                name: format!("{}_{}", config.bin_name, sub_name),
                metadata: subcommand,
            });
        }
    }
    commands
}

/// Iterate immediate subcommands using their configured name or app-name
/// fallback.
fn iter_subcommands(
    metadata: &LocalizedDocMetadata,
) -> impl Iterator<Item = (&str, &LocalizedDocMetadata)> {
    metadata.subcommands.iter().map(|subcommand| {
        (
            subcommand
                .bin_name
                .as_deref()
                .unwrap_or(&subcommand.app_name),
            subcommand,
        )
    })
}

/// Preserve supplied locales and optionally select a source for an `en-US`
/// fallback.
///
/// An existing `en-US` locale suppresses fallback generation; when none exists,
/// the first supplied locale is reused as fallback content if requested.
fn resolve_locales(
    locales: &[LocalizedDocMetadata],
    should_ensure_en_us: bool,
) -> (&[LocalizedDocMetadata], Option<&LocalizedDocMetadata>) {
    let has_en_us = locales.iter().any(|locale| locale.locale == "en-US");
    let fallback = if should_ensure_en_us && !has_en_us {
        locales.first()
    } else {
        None
    };
    (locales, fallback)
}

#[cfg(test)]
mod tests {
    //! Unit tests for locale resolution in the `PowerShell` generator.

    use super::*;
    use crate::powershell::test_fixtures;
    use camino::Utf8PathBuf;
    use rstest::rstest;

    #[rstest]
    #[case(&["fr-FR"], true, true)]
    #[case(&["en-US"], true, false)]
    fn resolve_locales_handles_en_us_fallback(
        #[case] locale_names: &[&str],
        #[case] should_ensure_en_us: bool,
        #[case] should_have_fallback: bool,
    ) {
        let locales = locale_names
            .iter()
            .map(|locale| test_fixtures::minimal_doc(locale, "Fixture"))
            .collect::<Vec<_>>();
        let (resolved, fallback) = resolve_locales(&locales, should_ensure_en_us);
        assert_eq!(resolved.len(), locales.len());
        assert_eq!(fallback.is_some(), should_have_fallback);
    }

    #[rstest]
    fn split_subcommands_adds_wrapper_and_help_entries() {
        let mut metadata = test_fixtures::minimal_doc_with_subcommand();
        metadata.subcommands.push(LocalizedDocMetadata {
            app_name: "audit".to_owned(),
            about: "Audit".to_owned(),
            ..test_fixtures::minimal_doc("en-US", "Audit")
        });
        let config = PowerShellConfig {
            out_dir: Utf8PathBuf::from("target/orthohelp-test"),
            module_name: ModuleName::new("Fixture"),
            module_version: ModuleVersion::new("0.1.0"),
            bin_name: BinaryName::new("fixture"),
            export_aliases: Vec::new(),
            should_include_common_parameters: true,
            should_split_subcommands: true,
            help_info_uri: None,
            should_ensure_en_us: true,
        };

        let exported = build_functions_to_export(&metadata, &config);
        let commands = build_command_specs(&metadata, &config)
            .into_iter()
            .map(|command| command.name)
            .collect::<Vec<_>>();

        assert_eq!(exported, ["fixture", "fixture_greet", "fixture_audit"]);
        assert_eq!(commands, ["fixture", "fixture_greet", "fixture_audit"]);
    }
}
