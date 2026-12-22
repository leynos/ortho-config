//! `OrthoConfig` trait implementation generation helpers.
//!
//! These functions emit the runtime glue that wires the derive macro outputs
//! into the library traits. Keeping the generation logic separate from the
//! procedural macro entrypoint makes the flow easier to audit and test.

use proc_macro2::TokenStream;
use quote::quote;
use syn::Ident;

use crate::{CliFieldInfo, MacroComponents};

use super::structs::{generate_cli_struct, generate_defaults_struct};

/// Generate the `OrthoConfig` trait implementation.
pub(crate) fn generate_ortho_impl(
    config_ident: &Ident,
    components: &MacroComponents,
    krate: &TokenStream,
) -> TokenStream {
    let MacroComponents {
        cli_ident,
        load_impl,
        prefix_fn,
        ..
    } = components;
    let hook = components.post_merge_hook.then(|| {
        quote! {
            fn __ortho_config_subcommand_hook(
                &mut self,
                context: impl FnOnce() -> #krate::PostMergeContext,
            ) -> #krate::OrthoResult<()> {
                #krate::PostMergeHook::post_merge(self, &context())
            }
        }
    });
    let prefix_tokens = prefix_fn.clone().unwrap_or_else(|| quote! {});
    quote! {
        #load_impl

        impl #krate::OrthoConfig for #config_ident {
            fn load_from_iter<I, T>(iter: I) -> #krate::OrthoResult<Self>
            where
                I: IntoIterator<Item = T>,
                T: Into<std::ffi::OsString> + Clone,
            {
                #cli_ident::load_from_iter(iter)
            }

            fn load_from_iter_with_sources<I, T>(
                iter: I,
                discovery: #krate::SharedEnvSource,
                merge: #krate::SharedScanEnvSource,
            ) -> #krate::OrthoResult<Self>
            where
                I: IntoIterator<Item = T>,
                T: Into<std::ffi::OsString> + Clone,
            {
                #cli_ident::load_from_iter_with_sources(iter, discovery, merge)
            }

            #prefix_tokens
            #hook
        }

        const _: () = {
            fn _assert_deser<T: serde::de::DeserializeOwned>() {}
            let _ = _assert_deser::<#config_ident>;
        };
    }
}

/// Generate the extraction logic for a single field.
///
/// Produces a `TokenStream` that extracts the field value from the base map
/// and inserts it into the output map. For fields with `cli_default_as_absent`,
/// checks `value_source()` to ensure only explicitly provided values are included.
fn generate_field_extraction(field: &CliFieldInfo) -> TokenStream {
    let field_key = &field.serialized_key;
    let arg_id = &field.arg_id;

    // Common logic for moving a value from base_map to the output map
    let move_value = quote! {
        if let Some(value) = base_map.remove(#field_key) {
            map.insert(#field_key.to_owned(), value);
        }
    };

    if field.is_default_as_absent {
        // Check value_source before including this field
        quote! {
            if matches.value_source(#arg_id)
                == Some(clap::parser::ValueSource::CommandLine)
            {
                #move_value
            }
        }
    } else {
        // Include normally (already in sanitised base)
        move_value
    }
}

/// Generate helper functions for pruning null values from `serde_json` trees.
///
/// This returns a `TokenStream` containing helper functions that remove `null`
/// values from objects and arrays, and collapses empty nested objects to `null`.
fn generate_prune_nulls_helpers() -> TokenStream {
    quote! {
        fn prune_nulls_inner(value: &mut serde_json::Value, is_root: bool) {
            match value {
                serde_json::Value::Object(map) => {
                    for value in map.values_mut() {
                        prune_nulls_inner(value, false);
                    }
                    map.retain(|_, value| !value.is_null());
                    if !is_root && map.is_empty() {
                        *value = serde_json::Value::Null;
                    }
                }
                serde_json::Value::Array(values) => {
                    for value in values.iter_mut() {
                        prune_nulls_inner(value, false);
                    }
                    values.retain(|value| !value.is_null());
                }
                _ => {}
            }
        }

        fn prune_nulls(value: &mut serde_json::Value) {
            prune_nulls_inner(value, true);
        }
    }
}

/// Generate the `CliValueExtractor` trait implementation.
///
/// This generates code that uses clap's `ArgMatches::value_source()` to
/// distinguish between values explicitly provided on the CLI and clap defaults.
/// Fields marked with `cli_default_as_absent` are only included when the user
/// explicitly provided them.
///
/// If no fields have `cli_default_as_absent`, no implementation is generated
/// because the blanket impl in `ortho_config` covers the default case.
fn generate_cli_value_extractor_impl(
    config_ident: &Ident,
    cli_field_info: &[CliFieldInfo],
    krate: &TokenStream,
) -> TokenStream {
    let has_default_as_absent = cli_field_info.iter().any(|f| f.is_default_as_absent);

    if !has_default_as_absent {
        return quote! {};
    }

    let field_extractions: Vec<TokenStream> = cli_field_info
        .iter()
        .map(generate_field_extraction)
        .collect();

    let prune_nulls_helpers = generate_prune_nulls_helpers();

    // Derive output compiles in the caller's crate, so a
    // `#[cfg(feature = "serde_json")]` guard here would test the caller's
    // features instead of OrthoConfig's. `ortho_config` does not build without
    // its `serde_json` feature, so the implementation is emitted
    // unconditionally; see "Feature gates in generated code" in the
    // developers' guide before adding a feature-dependent expansion.
    quote! {
        impl #krate::CliValueExtractor for #config_ident {
            fn extract_user_provided(
                &self,
                matches: &clap::ArgMatches,
            ) -> #krate::OrthoResult<#krate::serde_json::Value> {
                use #krate::OrthoResultExt;
                use #krate::serde_json;

                #prune_nulls_helpers

                // Serialize self (the parsed CLI struct) and strip null values so
                // absent options do not clobber file/environment defaults.
                let mut base = serde_json::to_value(self).into_ortho()?;
                prune_nulls(&mut base);

                let mut base_map = match base {
                    serde_json::Value::Object(m) => m,
                    other => {
                        return Err(std::sync::Arc::new(#krate::OrthoError::Validation {
                            key: String::from("cli"),
                            message: format!(
                                "expected parsed CLI values to serialize to an object, got {other:?}",
                            ),
                        }));
                    }
                };

                let mut map = serde_json::Map::new();

                #(#field_extractions)*

                Ok(serde_json::Value::Object(map))
            }
        }
    }
}

/// Compose the complete trait implementation output.
///
/// Combines the CLI parser struct, defaults struct, and `OrthoConfig` impl into
/// a single token stream ready for procedural macro expansion.
pub(crate) fn generate_trait_implementation(
    config_ident: &Ident,
    components: &MacroComponents,
    krate: &TokenStream,
) -> TokenStream {
    let cli_struct = generate_cli_struct(config_ident, components);
    let defaults_struct = generate_defaults_struct(config_ident, components);
    let ortho_impl = generate_ortho_impl(config_ident, components, krate);
    let cli_extractor_impl =
        generate_cli_value_extractor_impl(config_ident, &components.cli_field_info, krate);
    quote! {
        #cli_struct
        #defaults_struct
        #ortho_impl
        #cli_extractor_impl
    }
}

#[cfg(test)]
mod tests {
    //! Unit tests for the `CliValueExtractor` generator.

    use super::generate_cli_value_extractor_impl;
    use anyhow::{Context, Result, ensure};
    use quote::quote;
    use syn::parse_str;
    /// The expansion must not test features, because it compiles in the crate
    /// that invokes the derive.
    ///
    /// A `#[cfg(feature = "serde_json")]` guard in the expansion is evaluated
    /// against the caller's features, so an application without its own
    /// `serde_json` feature was told that `cli_default_as_absent` needs one, even
    /// though `OrthoConfig` enables its own `serde_json` feature by default.
    #[test]
    fn cli_default_as_absent_extractor_ignores_the_callers_features() -> Result<()> {
        let ident = parse_str("ServeArgs").context("parse ServeArgs ident")?;
        let fields = [crate::CliFieldInfo {
            field_name: "port".to_owned(),
            serialized_key: "port".to_owned(),
            deserialized_key: "port".to_owned(),
            arg_id: "port".to_owned(),
            is_default_as_absent: true,
        }];
        let rendered = generate_cli_value_extractor_impl(&ident, &fields, &quote! { ortho_config })
            .to_string();
        ensure!(
            rendered.contains("impl ortho_config :: CliValueExtractor for ServeArgs"),
            "the extractor implementation should be emitted: {rendered}"
        );
        ensure!(
            !rendered.contains("cfg") && !rendered.contains("compile_error"),
            "the expansion must not test the caller's features: {rendered}"
        );
        Ok(())
    }
}
