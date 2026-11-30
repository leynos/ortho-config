//! Per-field merge policy handed to declarative merge generation.
//!
//! A layer may spell a field under any key `#[serde(alias = "...")]` accepts.
//! Serde resolves those spellings to one field, but the merge engine overlays
//! JSON objects by key, so a lower layer's canonical spelling and a higher
//! layer's alias spelling would both survive the merge and deserialization
//! would reject the result as a duplicate field. The derive records each such
//! field's canonical key and aliases so the generated merge can rename an
//! unambiguous alias spelling to the canonical key before overlaying.
//!
//! This module also carries the collection strategy the merge must apply, so
//! the generator receives one plan rather than a growing argument list.

use syn::Field;

use super::r#override::CollectionStrategies;
use crate::derive::parse::{
    FieldAttrs, SerdeRenameAll, serde_deserialized_field_key, serde_field_aliases,
    serde_field_is_flattened, serde_field_skips_deserialization,
};

/// One field's canonical deserialization key and its accepted aliases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AliasSupersession {
    /// The key Serde reads for the field.
    pub(crate) canonical: String,
    /// Alternative spellings Serde accepts for the same field.
    pub(crate) aliases: Vec<String>,
}

/// Everything declarative merge generation reads about a struct's fields.
#[derive(Clone, Copy)]
pub(crate) struct MergePlan<'a> {
    /// Collection merge rules keyed by Rust field name.
    pub(crate) strategies: &'a CollectionStrategies,
    /// Fields whose alias spellings must be canonicalized before overlaying.
    pub(crate) alias_supersessions: &'a [AliasSupersession],
}

/// Whether the field is keyed by its own name in the merged JSON.
///
/// A subcommand selector, a field skipped for deserialization, and a flattened
/// field have no key of their own, so no alias spelling can collide with a
/// canonical one.
fn has_own_key(field: &Field, attrs: &FieldAttrs) -> syn::Result<bool> {
    if attrs.cli.is_subcommand() {
        return Ok(false);
    }
    if serde_field_skips_deserialization(&field.attrs)? {
        return Ok(false);
    }
    Ok(!serde_field_is_flattened(&field.attrs)?)
}

/// Collect the fields whose accepted aliases the merge must canonicalize.
///
/// Mirrors the schema's participant filter: a subcommand selector, a field
/// skipped for deserialization, and a flattened field have no key of their own,
/// so no alias spelling can collide with their canonical one. An alias that
/// repeats the canonical key is dropped rather than treated as a second
/// spelling, matching Serde's own resolution.
pub(crate) fn collect_alias_supersessions(
    fields: &[Field],
    field_attrs: &[FieldAttrs],
    deserialize_rename_all: Option<SerdeRenameAll>,
) -> syn::Result<Vec<AliasSupersession>> {
    let mut canonicalizations = Vec::new();
    for (field, attrs) in fields.iter().zip(field_attrs) {
        if !has_own_key(field, attrs)? {
            continue;
        }
        let canonical = serde_deserialized_field_key(field, deserialize_rename_all)?;
        let aliases = serde_field_aliases(&field.attrs)?
            .into_iter()
            .filter(|alias| *alias != canonical)
            .collect::<Vec<_>>();
        if aliases.is_empty() {
            continue;
        }
        canonicalizations.push(AliasSupersession { canonical, aliases });
    }
    Ok(canonicalizations)
}

#[cfg(test)]
mod tests {
    //! Unit coverage for the alias collection filters.

    use super::*;
    use syn::parse_quote;

    /// Parse one field with its `#[serde(...)]` attributes.
    fn field(attrs: &proc_macro2::TokenStream) -> Field {
        parse_quote! {
            #attrs
            value: String
        }
    }

    #[test]
    fn a_renamed_field_collects_its_accepted_alias() {
        let fields = [field(&quote::quote! {
            #[serde(rename = "service_port", alias = "port")]
        })];
        let collected = collect_alias_supersessions(&fields, &[FieldAttrs::default()], None)
            .expect("the alias parses");
        assert_eq!(
            collected,
            vec![AliasSupersession {
                canonical: "service_port".to_owned(),
                aliases: vec!["port".to_owned()],
            }],
            "the canonical key must pair with its accepted alias"
        );
    }

    #[test]
    fn a_field_without_aliases_contributes_nothing() {
        let fields = [field(&quote::quote! { #[serde(rename = "service_port")] })];
        let collected = collect_alias_supersessions(&fields, &[FieldAttrs::default()], None)
            .expect("the rename parses");
        assert!(
            collected.is_empty(),
            "a plain rename has no second spelling to canonicalize"
        );
    }

    #[test]
    fn an_alias_repeating_the_canonical_key_is_dropped() {
        let fields = [field(&quote::quote! {
            #[serde(rename = "service_port", alias = "service_port")]
        })];
        let collected = collect_alias_supersessions(&fields, &[FieldAttrs::default()], None)
            .expect("the alias parses");
        assert!(
            collected.is_empty(),
            "a canonical key repeated as an alias is not a second spelling"
        );
    }
}
