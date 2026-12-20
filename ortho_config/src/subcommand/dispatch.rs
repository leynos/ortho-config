//! Shared entry points for derived dispatch and standalone payload loaders.
//!
//! The optional source pair selects injected discovery and scanning together.
//! Standalone wrappers omit the dispatched name to retain parser inference.

use super::{
    Prefix, SelectedSubcommandSources, SubcommandCliMatches, load_file_and_env_defaults, sources,
};
use crate::{
    CliValueExtractor, OrthoConfig, OrthoResult, RequiredConfigSchema, sanitized_provider,
};
use clap::CommandFactory;
use figment::{Figment, providers::Serialized};

/// Merge a payload such as `RunArgs` under its selected variant name.
///
/// # Errors
///
/// Propagates layer and required-value errors with the selected routes.
pub fn merge<T>(
    cli: &T,
    name: Option<&str>,
    injected: Option<SelectedSubcommandSources<'_>>,
) -> OrthoResult<T>
where
    T: OrthoConfig + serde::Serialize + Default + CommandFactory + RequiredConfigSchema,
{
    let prefix = Prefix::dispatched(T::prefix(), name);
    let finish = |fig: &Figment| sources::finish_with_required_values(fig, &prefix);
    if let Some(pair) = injected {
        return sources::recorded_load(
            || sources::injected_figment(&prefix, cli, pair.files, pair.merge_source),
            finish,
        );
    }
    let fig = load_file_and_env_defaults::<T>(&prefix, None)?.merge(sanitized_provider(cli)?);
    finish(&fig)
}

/// Merge a selected payload while keeping clap defaults below file settings.
///
/// # Errors
///
/// Also propagates errors extracting explicit command-line values.
pub fn merge_with_matches<T>(
    cli: &SubcommandCliMatches<'_, T>,
    name: Option<&str>,
    injected: Option<SelectedSubcommandSources<'_>>,
) -> OrthoResult<T>
where
    T: OrthoConfig
        + serde::Serialize
        + Default
        + CommandFactory
        + CliValueExtractor
        + RequiredConfigSchema,
{
    let prefix = Prefix::dispatched(T::prefix(), name);
    let finish = |fig: &Figment| sources::finish_with_required_values(fig, &prefix);
    if let Some(pair) = injected {
        return sources::recorded_load(
            || sources::injected_matches_figment(&prefix, cli, pair.files, pair.merge_source),
            finish,
        );
    }
    let fig = Figment::from(Serialized::defaults(T::default()))
        .merge(load_file_and_env_defaults::<T>(&prefix, None)?);
    let value = cli.cli.extract_user_provided(cli.matches)?;
    finish(&fig.merge(Serialized::defaults(value)))
}
