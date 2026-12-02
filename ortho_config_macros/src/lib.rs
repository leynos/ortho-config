//! Procedural macros for `ortho_config`.
//!
//! The current implementation of the [`OrthoConfig`] derive provides a basic
//! `load` method that layers configuration from a `config.toml` file,
//! environment variables, and now command-line arguments via `clap`. CLI flag
//! names are automatically generated from `snake_case` field names by replacing
//! underscores with hyphens. Generated long flags therefore never include
//! underscores; supply `cli_long` to specify them.

use proc_macro::TokenStream;
use quote::quote;
use syn::{DeriveInput, parse_macro_input};

mod derive {
    //! Implementation modules for the `OrthoConfig` derive macro.

    pub(crate) mod build;
    pub(crate) mod crate_path;
    pub(crate) mod generate;
    pub(crate) mod load_impl;
    pub(crate) mod parse;
    pub(crate) mod policy_impl;
}

mod components;
pub(crate) use components::MacroComponents;
use components::{MacroComponentArgs, build_macro_components};
mod selected_subcommand_merge;

mod subcommand_docs;

use derive::build::MergePlan;
use derive::generate::declarative::generate_declarative_impl;
use derive::generate::docs::{DocsArgs, generate_docs_impl};
use derive::generate::localization::{
    emit_identifier_artefact, emit_localization_impl, generate_localization_ids,
    parse_input, reject_incompatible_flatten, reject_spellingless_config_path, serde_rename_rules,
};
use derive::generate::ortho_impl::generate_trait_implementation;
use derive::generate::required_schema::RequiredSchemaSource;
use derive::parse::{
    is_clap_command_attribute, parse_input, parse_schema_input, reject_spellingless_config_path,
    serde_rename_rules,
    parse_input, reject_incompatible_flatten, reject_spellingless_config_path, serde_rename_rules,
};


};
};

/// Derive macro for the
/// [`OrthoConfig`](https://docs.rs/ortho_config/latest/ortho_config/trait.OrthoConfig.html)
/// trait.
///
/// # Errors
///
/// Returns a compile-time error if invoked on a struct that contains unnamed fields.
#[proc_macro_derive(OrthoConfig, attributes(ortho_config))]
pub fn derive_ortho_config(input_tokens: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input_tokens as DeriveInput);
    match expand_ortho_config(&derive_input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Expand every implementation the configuration root derive emits.
///
/// Errors propagate with `?` so the proc-macro entry point has one place to
/// convert them into a `compile_error!` invocation.
fn expand_ortho_config(derive_input: &DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    let (ident, fields, struct_attrs, field_attrs) = parse_input(derive_input)?;
    // Only this derive emits discovery, and discovery reads the parsed
    // `config_path` argument unconditionally. The shared field parser cannot
    // enforce that: `RequiredConfigSchema` accepts the same struct and
    // generates no parser.
    reject_spellingless_config_path(&fields, &field_attrs)?;
    // The schema-only derive composes flattened fields through Serde, but a
    // generated CLI, default, or collection layer cannot name a key for one.
    reject_incompatible_flatten(&fields, &field_attrs)?;
    let serde_rename_rules = serde_rename_rules(&derive_input.attrs)?;
    let has_clap_container = derive_input.attrs.iter().any(is_clap_command_attribute);
    let krate = derive::crate_path::resolve(struct_attrs.crate_path.as_ref());
    let component_args = MacroComponentArgs {
        ident: &ident,
        fields: &fields,
        struct_attrs: &struct_attrs,
        field_attrs: &field_attrs,
        serde_rename_rules,
        krate: &krate,
    };
    let components = build_macro_components(&component_args)?;
    let core_tokens = generate_trait_implementation(&ident, &components, &krate);
    let declarative_impl = generate_declarative_impl(
        &ident,
        MergePlan {
            strategies: &components.collection_strategies,
            alias_supersessions: &components.alias_supersessions,
        },
        components.post_merge_hook,
        &krate,
    );
    let required_schema_impl = RequiredSchemaSource {
        ident: &ident,
        generics: &derive_input.generics,
        fields: &fields,
        field_attrs: &field_attrs,
        struct_attrs: &struct_attrs,
        container_attrs: &derive_input.attrs,
        cli_metadata: &components.cli_field_metadata,
        materializes_defaults: true,
        krate: &krate,
    }
    .generate()?;
    let localization_ids = generate_localization_ids(&struct_attrs, &ident, &fields, &field_attrs)?;
    let docs_impl = generate_docs_impl(&DocsArgs {
        ident: &ident,
        fields: &fields,
        field_attrs: &field_attrs,
        struct_attrs: &struct_attrs,
        serde_deserialize_rename_all: serde_rename_rules.deserialize,
        has_clap_container,
        cli_fields: &components.cli_field_metadata,
        localization_ids: &localization_ids,
        krate: &krate,
    })?;
    emit_identifier_artefact(&localization_ids, &ident)?;
    let localization_impl = emit_localization_impl(&localization_ids, &ident, &krate);
    Ok(quote! {
        #core_tokens
        #declarative_impl
        #required_schema_impl
        #docs_impl
        #localization_impl
    })
}

/// Derive the required-value schema for a nested configuration type.
///
/// Apply this to a type used with `#[ortho_config(nested)]` on a field of a
/// configuration root. The implementation records the type's own field keys
/// and requiredness; it does not create a CLI, a loader, or a discovery
/// policy, so a child type never needs to implement `OrthoConfig` merely to
/// expose a schema.
///
/// Do not combine this derive with `#[derive(OrthoConfig)]`: the configuration
/// root's derive already emits the implementation, and adding both produces a
/// duplicate-implementation error.
///
/// # Errors
///
/// Returns a compile-time error if invoked on a struct that contains unnamed
/// fields or on an item that is not a struct.
#[proc_macro_derive(RequiredConfigSchema, attributes(ortho_config))]
pub fn derive_required_config_schema(input_tokens: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input_tokens as DeriveInput);
    match expand_required_config_schema(&derive_input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Expand the schema implementation for a nested configuration type.
fn expand_required_config_schema(
    derive_input: &DeriveInput,
) -> syn::Result<proc_macro2::TokenStream> {
    let (ident, fields, struct_attrs, field_attrs) = parse_schema_input(derive_input)?;
    let krate = derive::crate_path::resolve(struct_attrs.crate_path.as_ref());
    RequiredSchemaSource {
        ident: &ident,
        generics: &derive_input.generics,
        fields: &fields,
        field_attrs: &field_attrs,
        struct_attrs: &struct_attrs,
        container_attrs: &derive_input.attrs,
        cli_metadata: &[],
        materializes_defaults: false,
        krate: &krate,
    }
    .generate()
}

/// Derive macro for the `ortho_config::SelectedSubcommandMerge` trait.
///
/// Apply this derive to a `clap::Subcommand` enum to generate a
/// `load_and_merge_selected` method that merges configuration defaults for the
/// selected variant.
///
/// Variants can opt into `ArgMatches`-aware merging (required for
/// `cli_default_as_absent` support) using `#[ortho_subcommand(with_matches)]`.
#[proc_macro_derive(SelectedSubcommandMerge, attributes(ortho_subcommand, ortho_config))]
pub fn derive_selected_subcommand_merge(input_tokens: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input_tokens as DeriveInput);
    match selected_subcommand_merge::derive_selected_subcommand_merge(derive_input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Derive macro for the `ortho_config::docs::OrthoConfigSubcommandDocs` trait.
///
/// Apply this derive to a `clap::Subcommand` enum whose variants each wrap a
/// single argument struct that implements `OrthoConfigDocs`.
#[proc_macro_derive(OrthoConfigSubcommandDocs, attributes(ortho_config))]
pub fn derive_subcommand_docs(input_tokens: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input_tokens as DeriveInput);
    match subcommand_docs::derive_subcommand_docs(derive_input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Metadata about a configuration field's CLI and Serde spellings.
///
/// The value extractor and the generated sparse CLI layer both use these
/// spellings to decide whether a field was supplied and where its parsed value
/// lives.
#[derive(Clone)]
pub(crate) struct CliFieldInfo {
    /// The Rust member name used by the generated CLI struct's serialization.
    ///
    /// The synthetic CLI struct keeps the source field's identifier and does
    /// not copy a `#[serde(rename)]`, so this is the key the parsed CLI object
    /// carries. It can differ from both [`Self::arg_id`] and
    /// [`Self::serialized_key`].
    pub field_name: String,
    /// The field name used by serde during serialization.
    ///
    /// This respects `#[serde(rename = "...")]` and `#[serde(rename_all = "...")]`
    /// so `CliValueExtractor` can reliably map values from `serde_json::to_value(self)`.
    pub serialized_key: String,
    /// The key serde accepts for this field when deserializing.
    ///
    /// The defaults and sparse CLI layers are both inputs to the configuration
    /// deserializer, so they must agree on this key. It differs from
    /// [`Self::serialized_key`] under a serialize-only rename, and from
    /// [`Self::field_name`] under any rename.
    pub deserialized_key: String,
    /// The clap argument ID used with `ArgMatches::value_source()`.
    ///
    /// This is the `id = "..."` override from `#[arg(...)]`/`#[clap(...)]` when
    /// present, otherwise the field identifier (`snake_case`).
    pub arg_id: String,
    /// Whether this field has the `cli_default_as_absent` attribute.
    pub is_default_as_absent: bool,
}

#[cfg(test)]
mod tests;
