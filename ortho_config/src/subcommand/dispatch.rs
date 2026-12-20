//! Shared entry points for derived dispatch and standalone payload loaders.
//!
//! The optional source pair selects injected discovery and scanning together.
//! Standalone wrappers omit the dispatched name to retain parser inference.

use super::{
    Prefix, SelectedSubcommandSources, SubcommandCliMatches, SubcommandLayers,
    load_file_and_env_defaults, sources,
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
    let finish = |fig: &SubcommandLayers| finish_payload(fig, &prefix, None);
    if let Some(pair) = injected {
        return sources::recorded_load(
            || sources::injected_figment(&prefix, cli, pair.files, pair.merge_source),
            finish,
        );
    }
    let mut fig = load_file_and_env_defaults::<T>(&prefix, None)?;
    fig.fig = fig.fig.merge(sanitized_provider(cli)?);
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
    let finish = |fig: &SubcommandLayers| finish_payload(fig, &prefix, Some(cli.matches));
    if let Some(pair) = injected {
        return sources::recorded_load(
            || sources::injected_matches_figment(&prefix, cli, pair.files, pair.merge_source),
            finish,
        );
    }
    let mut layers = load_file_and_env_defaults::<T>(&prefix, None)?;
    let value = cli.cli.extract_user_provided(cli.matches)?;
    layers.fig = Figment::from(Serialized::defaults(T::default()))
        .merge(layers.fig)
        .merge(Serialized::defaults(value));
    finish(&layers)
}

/// Finish each typed subcommand once, including the non-JSON extraction path.
fn finish_payload<T>(
    fig: &SubcommandLayers,
    prefix: &Prefix,
    matches: Option<&clap::ArgMatches>,
) -> OrthoResult<T>
where
    T: OrthoConfig + CommandFactory + RequiredConfigSchema,
{
    let mut result: T = sources::finish_with_required_values(&fig.fig, prefix)?;
    result.__ortho_config_subcommand_hook(|| {
        let mut context = crate::PostMergeContext::new(T::prefix());
        for path in &fig.loaded {
            if let Some(utf8) = camino::Utf8Path::from_path(path) {
                context.with_file(utf8.to_owned());
            }
        }
        // Plain loaders accept a complete CLI layer. Only matches can
        // distinguish an explicit argument from a parser default.
        if matches.is_none_or(|args| {
            args.ids().any(|id| {
                args.value_source(id.as_str()) == Some(clap::parser::ValueSource::CommandLine)
            })
        }) {
            context.with_cli_input();
        }
        context
    })?;
    Ok(result)
}
