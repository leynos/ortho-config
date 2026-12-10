//! Shared fixtures for the clap surface resolver tests.
//!
//! The resolver tests parse declarations and compare the result with clap's
//! positional model from several modules, so the fixtures live here instead of
//! being duplicated or imported sideways between test modules.

use std::collections::HashMap;

use super::*;

/// Parses clap declarations for a field list.
pub(super) fn declarations(
    fields: &proc_macro2::TokenStream,
) -> (Vec<syn::Field>, Vec<FieldAttrs>) {
    let input: syn::DeriveInput = syn::parse2(quote::quote! {
        struct Fixture { #fields }
    })
    .expect("test fixture should parse");
    let syn::Data::Struct(data) = input.data else {
        panic!("test input must be a struct: {}", input.ident);
    };
    let parsed_fields: Vec<_> = data.fields.into_iter().collect();
    let attrs = parsed_fields
        .iter()
        .map(|field| {
            crate::derive::parse::parse_field_attrs(
                field,
                crate::derive::parse::ClapRenameAll::default(),
            )
        })
        .collect::<syn::Result<Vec<_>>>()
        .expect("test field attributes should parse");
    (parsed_fields, attrs)
}

/// Resolves declarations for a struct with no clap container helper.
pub(super) fn resolve(
    fields: &[syn::Field],
    attrs: &[FieldAttrs],
) -> HashMap<String, ResolvedClapArg> {
    resolve_with(fields, attrs, false, &ClapTrailingVarArg::Absent)
}

/// Resolves declarations, optionally with a clap container helper.
pub(super) fn resolve_with(
    fields: &[syn::Field],
    attrs: &[FieldAttrs],
    has_clap_container: bool,
    trailing: &ClapTrailingVarArg,
) -> HashMap<String, ResolvedClapArg> {
    resolve_clap_args(fields, attrs, has_clap_container, trailing)
        .expect("declarations should resolve")
}
