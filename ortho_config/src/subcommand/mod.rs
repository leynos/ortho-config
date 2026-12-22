//! Utilities for loading configuration for individual subcommands.
//!
//! Resolves defaults from files and the environment and exposes the
//! [`SubcmdConfigMerge`] trait for merging them with CLI arguments, and
//! [`SelectedSubcommandMerge`] for deriving merge behaviour on subcommand enums.

#[cfg(feature = "serde_json")]
use crate::{
    CliValueExtractor, OrthoMergeExt, OrthoResult, ProcessEnv, SharedScanEnvSource,
    load_config_file, sanitized_provider,
};
#[cfg(feature = "serde_json")]
use clap::{ArgMatches, CommandFactory};
#[cfg(feature = "serde_json")]
use figment::providers::Serialized;
#[cfg(feature = "serde_json")]
use figment::{Figment, providers::Env};
#[cfg(feature = "serde_json")]
use serde::de::DeserializeOwned;
#[cfg(feature = "serde_json")]
use std::path::{Path, PathBuf};
#[cfg(feature = "serde_json")]
use uncased::Uncased;

#[cfg(feature = "serde_json")]
mod config_merge;

#[doc(hidden)]
#[cfg(feature = "serde_json")]
pub mod dispatch;

#[cfg(feature = "serde_json")]
mod injected_env;

mod paths;

#[cfg(feature = "serde_json")]
mod selected;

#[cfg(feature = "serde_json")]
mod sources;

mod types;

/// Retain successful reads in precedence order even for string providers.
#[cfg(feature = "serde_json")]
pub(super) struct SubcommandLayers {
    /// Merged providers for extraction.
    fig: Figment,
    /// Successfully parsed files in merge order.
    loaded: Vec<PathBuf>,
}

#[cfg(feature = "serde_json")]
pub use config_merge::SubcmdConfigMerge;
#[cfg(feature = "serde_json")]
use paths::candidate_paths_at;
pub use paths::push_stem_candidates;
#[cfg(feature = "serde_json")]
pub use selected::{
    LoadGlobalsAndSelectedSubcommandError, SelectedSubcommandMerge, SelectedSubcommandMergeError,
    SelectedSubcommandSources, load_globals_and_merge_selected_subcommand,
    load_globals_and_merge_selected_subcommand_with_sources,
};
#[cfg(feature = "serde_json")]
pub use sources::{
    SubcommandCliMatches, SubcommandFileContext,
    load_and_merge_subcommand_for_with_matches_with_sources,
    load_and_merge_subcommand_for_with_matches_with_sources_at,
    load_and_merge_subcommand_for_with_sources, load_and_merge_subcommand_for_with_sources_at,
    load_and_merge_subcommand_with_matches_with_sources,
    load_and_merge_subcommand_with_matches_with_sources_at, load_and_merge_subcommand_with_sources,
    load_and_merge_subcommand_with_sources_at,
};
pub use types::{CmdName, Prefix};
/// Load and merge `[cmds.<name>]` sections from the given paths.
///
/// For each provided path, loads the configuration file and merges the
/// `[cmds.<name>]` section into a single `Figment` instance. Only the focused
/// section for the given subcommand is merged from each file.
///
/// # Parameters
/// - `paths`: Slice of file paths to search for configuration.
/// - `name`: The subcommand name whose configuration section to load.
///
/// # Returns
/// A `Figment` instance containing the merged configuration for the subcommand,
/// or an error if loading fails.
#[cfg(feature = "serde_json")]
fn load_from_files(paths: &[PathBuf], name: &CmdName) -> OrthoResult<SubcommandLayers> {
    let mut fig = Figment::new();
    let mut loaded = Vec::new();
    for p in paths {
        if let Some(file_fig) = load_config_file(p)? {
            loaded.push(p.clone());
            fig = fig.merge(file_fig.focus(&format!("cmds.{}", name.as_str())));
        }
    }
    Ok(SubcommandLayers { fig, loaded })
}

/// Render the environment namespace a selected subcommand's provider reads.
///
/// The suffix underscore separates the command name from the first key
/// segment, and a configured prefix keeps at most one trailing underscore so
/// the namespace is stable however the prefix was written.
pub(super) fn subcommand_env_prefix(prefix: &Prefix, name: &CmdName) -> String {
    let raw = prefix.raw();
    let raw_without_suffix = raw.strip_suffix('_').unwrap_or(raw);
    if raw_without_suffix.is_empty() {
        format!("CMDS_{}_", name.env_key())
    } else {
        format!("{raw_without_suffix}_CMDS_{}_", name.env_key())
    }
}

/// Gather file defaults and the selected subcommand environment layer.
///
/// A supplied scanning source changes only the environment provider; file
/// search remains process-independent and follows the configured prefix.
///
/// # Errors
///
/// Returns gathering errors from file loading or from the selected environment
/// provider without exposing either source's raw values in telemetry.
#[cfg(feature = "serde_json")]
pub(super) fn load_file_and_env_defaults<T>(
    prefix: &Prefix,
    merge_source: Option<SharedScanEnvSource>,
) -> OrthoResult<SubcommandLayers>
where
    T: CommandFactory,
{
    let process_env = ProcessEnv;
    load_file_and_env_defaults_at::<T>(
        prefix,
        SubcommandFileContext::new(Path::new("."), &process_env),
        merge_source,
    )
}

/// Gather defaults using an explicit base and lookup-only source.
///
/// # Errors
///
/// Returns a file-discovery error when an XDG candidate path cannot be probed,
/// or a gathering error when a selected file cannot be loaded or the environment
/// provider fails.
pub(super) fn load_file_and_env_defaults_at<T>(
    prefix: &Prefix,
    files: SubcommandFileContext<'_>,
    merge_source: Option<SharedScanEnvSource>,
) -> OrthoResult<SubcommandLayers>
where
    T: CommandFactory,
{
    let name = prefix.command_name::<T>();
    let paths = candidate_paths_at(prefix, files.base, files.discovery)?;
    let SubcommandLayers { mut fig, loaded } = load_from_files(&paths, &name)?;

    let env_prefix = subcommand_env_prefix(prefix, &name);
    fig = match merge_source {
        Some(source) => fig.merge(sources::env_provider(&env_prefix, source)),
        None => fig.merge(
            Env::prefixed(&env_prefix)
                .map(|key| Uncased::from(key))
                .split("__"),
        ),
    };

    Ok(SubcommandLayers { fig, loaded })
}

/// Loads defaults for a subcommand and merges CLI-provided values over them.
///
/// This convenience function loads default configuration from files and
/// environment variables using the given prefix, then overlays values provided
/// via the CLI. CLI-provided values override file or environment defaults.
///
/// # Errors
///
/// Returns [`crate::OrthoError::Merge`] if CLI values cannot be merged or if
/// deserialization fails. Because CLI merging occurs, this function does not
/// return [`crate::OrthoError::Gathering`].
///
/// # Examples
///
/// ```rust,no_run
/// use ortho_config::subcommand::load_and_merge_subcommand;
/// use ortho_config::subcommand::Prefix;
/// # use clap::Parser;
/// #[derive(clap::Parser, serde::Serialize, serde::Deserialize, Default)]
/// struct MyCmd {
///     #[clap(long)]
///     value: Option<String>,
/// }
///
/// # fn main() -> ortho_config::OrthoResult<()> {
/// // Assume configuration files default `value` to "file".
/// let prefix = Prefix::new("MYAPP");
/// let cli = MyCmd { value: Some("cli".to_string()) };
/// let config = load_and_merge_subcommand(&prefix, &cli)?;
/// // Assert CLI overrides defaults (assuming a file/env default of "file").
/// assert_eq!(config.value.as_deref(), Some("cli"));
/// # Ok(())
/// # }
/// ```
#[cfg(feature = "serde_json")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde_json")))]
pub fn load_and_merge_subcommand<T>(prefix: &Prefix, cli: &T) -> OrthoResult<T>
where
    T: serde::Serialize + DeserializeOwned + Default + CommandFactory,
{
    // Gathering phase: resolve file/env defaults before CLI overrides so any
    // failures here are reported as `Gathering` errors.
    let fig = load_file_and_env_defaults::<T>(prefix, None)?.fig;

    // Merge phase: CLI overrides and final extraction failures map to `Merge`.
    fig.merge(sanitized_provider(cli)?)
        .extract()
        .into_ortho_merge()
}

/// Merge subcommand defaults using the struct's configured prefix.
///
/// Loads default configuration values for the subcommand from files and
/// environment variables, then merges CLI-provided values over these defaults.
/// The prefix is determined by the `OrthoConfig` implementation of the type.
/// Because the type carries a derived [`crate::RequiredConfigSchema`], absent
/// requirements are enumerated in one diagnostic rather than left for Serde to
/// report one at a time.
///
/// # Errors
///
/// Returns [`crate::OrthoError::MissingRequiredValues`] when a declared
/// requirement is absent, or [`crate::OrthoError::Merge`] if CLI values cannot
/// be merged or deserialization fails.
///
/// # Examples
///
/// ```rust,ignore
/// use ortho_config::subcommand::load_and_merge_subcommand_for;
/// use clap::Parser;
/// #[derive(clap::Parser, serde::Serialize, serde::Deserialize, Default)]
/// struct MyCmd { /* fields */ }
/// impl ortho_config::OrthoConfig for MyCmd {
///     fn load_and_merge(&self) -> Result<Self, ortho_config::OrthoError> where Self: serde::Serialize { todo!() }
///     fn load() -> Result<Self, ortho_config::OrthoError> { todo!() }
///     fn prefix() -> &'static str { "myapp" }
/// }
/// # fn main() -> ortho_config::OrthoResult<()> {
/// let cli = MyCmd::parse_from(&["mycmd"]);
/// let config = load_and_merge_subcommand_for(&cli)?;
/// # let _ = config;
/// # Ok(())
/// # }
/// ```
#[cfg(feature = "serde_json")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde_json")))]
pub fn load_and_merge_subcommand_for<T>(cli: &T) -> OrthoResult<T>
where
    T: crate::OrthoConfig
        + serde::Serialize
        + Default
        + CommandFactory
        + crate::RequiredConfigSchema,
{
    dispatch::merge(cli, None, None)
}

/// Loads defaults for a subcommand, respecting `cli_default_as_absent` fields.
///
/// This variant uses [`CliValueExtractor`] to distinguish between values
/// explicitly provided on the CLI and clap's default values. Fields marked with
/// `#[ortho_config(cli_default_as_absent)]` are excluded from the CLI merge
/// layer unless the user explicitly provided them, allowing file and environment
/// configuration to take precedence.
///
/// # Errors
///
/// Returns [`crate::OrthoError::Merge`] if CLI values cannot be merged or if
/// deserialisation fails.
///
/// # Examples
///
/// ```rust,no_run
/// use clap::{ArgMatches, CommandFactory, FromArgMatches, Parser};
/// use ortho_config::{OrthoConfig, OrthoResult};
/// use ortho_config::subcommand::{Prefix, load_and_merge_subcommand_with_matches};
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Parser, Deserialize, Serialize, OrthoConfig, Default)]
/// #[ortho_config(prefix = "APP_")]
/// struct MyCmd {
///     #[arg(long, default_value_t = String::from("default"))]
///     #[ortho_config(cli_default_as_absent)]
///     value: String,
/// }
///
/// # fn main() -> OrthoResult<()> {
/// let matches = MyCmd::command().get_matches();
/// let cli = MyCmd::from_arg_matches(&matches).expect("parse failed");
/// let prefix = Prefix::new("APP_");
/// let config = load_and_merge_subcommand_with_matches(&prefix, &cli, &matches)?;
/// // config.value comes from file/env if user didn't pass --value
/// # Ok(())
/// # }
/// ```
#[cfg(feature = "serde_json")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde_json")))]
pub fn load_and_merge_subcommand_with_matches<T>(
    prefix: &Prefix,
    cli: &T,
    matches: &ArgMatches,
) -> OrthoResult<T>
where
    T: serde::Serialize + DeserializeOwned + Default + CommandFactory + CliValueExtractor,
{
    let fig = Figment::from(Serialized::defaults(T::default()))
        .merge(load_file_and_env_defaults::<T>(prefix, None)?.fig);

    // Extract only user-provided CLI values, respecting cli_default_as_absent
    let cli_value = cli.extract_user_provided(matches)?;
    // Merge phase: CLI overrides and final extraction failures map to `Merge`.
    fig.merge(Serialized::defaults(cli_value))
        .extract()
        .into_ortho_merge()
}

/// Wrapper around [`load_and_merge_subcommand_with_matches`] using the struct's
/// configured prefix, enumerating absent required values.
///
/// # Errors
///
/// Returns [`crate::OrthoError::MissingRequiredValues`] when a declared
/// requirement is absent, or [`crate::OrthoError::Merge`] if CLI values cannot
/// be merged or deserialisation fails.
#[cfg(feature = "serde_json")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde_json")))]
pub fn load_and_merge_subcommand_for_with_matches<T>(
    cli: &T,
    matches: &ArgMatches,
) -> OrthoResult<T>
where
    T: crate::OrthoConfig
        + serde::Serialize
        + Default
        + CommandFactory
        + CliValueExtractor
        + crate::RequiredConfigSchema,
{
    dispatch::merge_with_matches(&SubcommandCliMatches::new(cli, matches), None, None)
}
