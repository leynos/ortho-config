//! Built by the fresh-consumer check from the packaged crate; never run.

// These exist in every feature selection, so naming them here proves that
// none of them needs a Cargo feature.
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
// Deliberately broken for one run: `SaphyrYaml` needs the `yaml` feature.
pub use ortho_config::file::SaphyrYaml;

#[derive(Debug, serde::Deserialize, serde::Serialize, ortho_config::OrthoConfig)]
struct Config {
    name: Option<String>,
}

fn main() {
    let load = <Config as ortho_config::OrthoConfig>::load;
    let _ = load;
}
