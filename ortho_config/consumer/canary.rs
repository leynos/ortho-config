//! Proves that a new project can derive and load an `ortho_config`
//! configuration, and that the public items named below need no Cargo feature:
//! each must exist in every feature selection.
//!
//! The `fresh-consumer` workflow builds this file in a new project against the
//! packaged crate, once for each selection in the
//! `[package.metadata.df12.consumer]` table of this crate's `Cargo.toml`. The
//! workspace build and its lockfile don't cover that. The result is never run.

pub use ortho_config::{
    Activation, CliFlagHint, CliValueExtractor, DeclarativeMerge,
    LoadGlobalsAndSelectedSubcommandError, MergeComposer, MergeLayer, MergeProvenance,
    OrthoJsonMergeExt, RequiredConfigSchema, RequiredSchemaError, RequiredSchemaStack, RouteHints,
    SchemaChildren, SchemaField, SelectedSubcommandMerge, SelectedSubcommandMergeError,
    SelectedSubcommandSources, SubcmdConfigMerge, SubcommandCliMatches, SubcommandFileContext,
    declarative, ensure_no_missing_required_values, load_and_merge_subcommand,
    load_and_merge_subcommand_for, load_and_merge_subcommand_for_with_matches,
    load_and_merge_subcommand_for_with_matches_with_sources,
    load_and_merge_subcommand_for_with_matches_with_sources_at,
    load_and_merge_subcommand_for_with_sources, load_and_merge_subcommand_for_with_sources_at,
    load_and_merge_subcommand_with_matches, load_and_merge_subcommand_with_matches_with_sources,
    load_and_merge_subcommand_with_matches_with_sources_at, load_and_merge_subcommand_with_sources,
    load_and_merge_subcommand_with_sources_at, load_globals_and_merge_selected_subcommand,
    load_globals_and_merge_selected_subcommand_with_sources, sanitize_value, sanitized_provider,
    serde_json, serialize_agent_context, serialize_agent_context_pretty, value_without_nones,
};

#[derive(Debug, serde::Deserialize, serde::Serialize, ortho_config::OrthoConfig)]
struct Config {
    name: Option<String>,
}

fn main() {
    let load = <Config as ortho_config::OrthoConfig>::load;
    let _ = load;
}
