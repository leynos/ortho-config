//! Generates `SelectedSubcommandMerge` implementations for subcommand enums.
//!
//! This module powers the derive macro by validating the input enum and
//! emitting the per-variant merge logic.

use proc_macro2::TokenStream;
use quote::quote;
use syn::DeriveInput;

use crate::derive::parse::clap_variant_name;

/// Detects whether a variant requests the parsed Clap matches required to
/// distinguish user input from parser defaults.
fn variant_has_matches(variant: &syn::Variant) -> syn::Result<bool> {
    let mut has_matches = false;
    for attr in &variant.attrs {
        if !attr.path().is_ident("ortho_subcommand") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("with_matches") {
                has_matches = true;
                return Ok(());
            }
            Err(meta.error("unsupported ortho_subcommand option"))
        })?;
    }
    Ok(has_matches)
}

/// Enforces the single tuple payload shape consumed by generated merge arms.
fn validate_tuple_variant(variant_ident: &syn::Ident, fields: &syn::Fields) -> syn::Result<()> {
    match fields {
        syn::Fields::Unnamed(unnamed_fields) if unnamed_fields.unnamed.len() == 1 => Ok(()),
        syn::Fields::Named(_) => Err(syn::Error::new_spanned(
            variant_ident,
            "named-field variants are not supported; use tuple variants like Variant(Args)",
        )),
        syn::Fields::Unnamed(_) => Err(syn::Error::new_spanned(
            variant_ident,
            "tuple variants must contain exactly one field",
        )),
        syn::Fields::Unit => Err(syn::Error::new_spanned(
            variant_ident,
            "unit variants are not supported; use Variant(Args)",
        )),
    }
}

/// Extract `crate = "..."` from `#[ortho_config(...)]` attributes.
fn parse_crate_path(attrs: &[syn::Attribute]) -> syn::Result<Option<syn::Path>> {
    let mut crate_path = None;
    for attr in attrs {
        if !attr.path().is_ident("ortho_config") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("crate") {
                return Err(meta.error("unsupported ortho_config option on enum"));
            }
            if crate_path.is_some() {
                return Err(meta.error("duplicate `crate` attribute"));
            }
            crate_path = Some(crate::derive::parse::lit_crate_path(&meta)?);
            Ok(())
        })?;
    }
    Ok(crate_path)
}

/// Route both loader families through the canonical command from clap.
/// Without a subcommand, ordinary legacy merges still infer the payload name.
fn merge_expr(
    has_matches: bool,
    selected_label: &syn::LitStr,
    krate: &TokenStream,
    sources: &TokenStream,
) -> TokenStream {
    if has_matches {
        quote! {{
            let (name, nested) = matches.subcommand().ok_or_else(|| {
                #krate::SelectedSubcommandMergeError::MissingSubcommandMatches {
                    selected: #selected_label,
                }
            })?;
            let cli = #krate::subcommand::SubcommandCliMatches::new(&args, nested);
            #krate::subcommand::dispatch::merge_with_matches(
                &cli, ::std::option::Option::Some(name), #sources,
            ).map_err(#krate::SelectedSubcommandMergeError::from)?
        }}
    } else {
        quote! {
            #krate::subcommand::dispatch::merge(
                &args, matches.subcommand_name(), #sources,
            ).map_err(#krate::SelectedSubcommandMergeError::from)?
        }
    }
}

/// Emits one match arm that replaces the selected variant payload with its
/// merged configuration value.
fn build_arm(variant_ident: &syn::Ident, merge_expr: &TokenStream) -> TokenStream {
    quote! {
        Self::#variant_ident(args) => {
            let merged = #merge_expr;
            Ok(Self::#variant_ident(merged))
        }
    }
}

/// Build the `SelectedSubcommandMerge` implementation for the input enum.
pub(crate) fn derive_selected_subcommand_merge(input: DeriveInput) -> syn::Result<TokenStream> {
    let crate_path = parse_crate_path(&input.attrs)?;
    let krate = crate::derive::crate_path::resolve(crate_path.as_ref());

    let ident = input.ident;
    let generics = input.generics;
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();

    let syn::Data::Enum(enum_data) = input.data else {
        return Err(syn::Error::new_spanned(
            ident,
            "SelectedSubcommandMerge can only be derived for enums",
        ));
    };

    let mut arms = Vec::new();
    let mut source_arms = Vec::new();
    for variant in enum_data.variants {
        let has_matches = variant_has_matches(&variant)?;
        let selected_label = clap_variant_name(&variant)?
            .unwrap_or_else(|| syn::LitStr::new(&variant.ident.to_string(), variant.ident.span()));

        let variant_ident = variant.ident;
        validate_tuple_variant(&variant_ident, &variant.fields)?;
        let merge_tokens = merge_expr(
            has_matches,
            &selected_label,
            &krate,
            &quote!(::std::option::Option::None),
        );
        arms.push(build_arm(&variant_ident, &merge_tokens));
        let sources = quote!(::std::option::Option::Some(#krate::SelectedSubcommandSources::new(files, merge_source)));
        let source_merge_tokens = merge_expr(has_matches, &selected_label, &krate, &sources);
        source_arms.push(build_arm(&variant_ident, &source_merge_tokens));
    }

    Ok(quote! {
        impl #impl_generics #krate::SelectedSubcommandMerge for #ident #ty_generics #where_clause {
            fn load_and_merge_selected(
                self,
                matches: &clap::ArgMatches,
            ) -> std::result::Result<Self, #krate::SelectedSubcommandMergeError> {
                match self {
                    #(#arms)*
                }
            }

            fn load_and_merge_selected_with_sources(
                self,
                matches: &clap::ArgMatches,
                files: #krate::SubcommandFileContext<'_>,
                merge_source: #krate::SharedScanEnvSource,
            ) -> std::result::Result<Self, #krate::SelectedSubcommandMergeError> {
                match self {
                    #(#source_arms)*
                }
            }
        }
    })
}
