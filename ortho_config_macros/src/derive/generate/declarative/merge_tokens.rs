//! Merge layer and finish token generation for declarative merge.
//!
//! Generates the core merge and finish method bodies for the `DeclarativeMerge`
//! trait implementation.

use proc_macro2::TokenStream;
use quote::quote;

use crate::derive::build::AliasSupersession;

use super::guards::generate_non_object_guard;

/// Borrowed collection fragments inserted into the generated `finish` method.
pub(super) struct FinishCollectionTokens<'a> {
    /// Pattern entries binding append state from the merge accumulator.
    pub append_destructured: &'a [TokenStream],
    /// Pattern entries binding replacement-map state from the accumulator.
    pub map_destructured: &'a [TokenStream],
    /// Statements copying accumulated vectors into the result overlay.
    pub append_inserts: &'a [TokenStream],
    /// Statements copying selected replacement maps into the result overlay.
    pub map_inserts: &'a [TokenStream],
}

/// Borrowed inputs for one `merge_layer` body.
#[derive(Clone, Copy)]
pub(super) struct MergeLayerArgs<'a> {
    /// Configuration type named in the non-object guard's diagnostic.
    pub(super) config_ident: &'a syn::Ident,
    /// Resolved crate path for generated code references.
    pub(super) krate: &'a TokenStream,
    /// Per-map-field replacement logic.
    pub(super) map_merge_logic: &'a [TokenStream],
    /// Per-vector-field append logic.
    pub(super) append_merge_logic: &'a [TokenStream],
    /// Fields whose alias spellings must be renamed before overlaying.
    pub(super) alias_supersessions: &'a [AliasSupersession],
}

/// Generate one canonicalization block per aliased field.
///
/// The block runs before collection strategies so later logic sees the same
/// key it would have seen had the layer used the canonical spelling. Only an
/// unambiguous alias is renamed: when a layer supplies the canonical key, or
/// more than one alias, the keys are left alone and Serde's own duplicate
/// detection reports the genuinely ambiguous input.
fn alias_supersession_tokens(
    krate: &TokenStream,
    canonicalizations: &[AliasSupersession],
) -> Vec<TokenStream> {
    canonicalizations
        .iter()
        .map(|entry| {
            let canonical = &entry.canonical;
            let aliases = &entry.aliases;
            quote! {
                #krate::declarative::supersede_alias_spellings(
                    &mut self.value,
                    &map,
                    #canonical,
                    &[#(#aliases),*],
                );
            }
        })
        .collect()
}

/// Generate the `merge_layer` method body.
///
/// Produces tokens that extract the JSON object from the layer, canonicalize
/// accepted alias spellings, apply map and append collection strategies, and
/// merge remaining fields into the state.
pub(super) fn merge_layer_tokens(args: MergeLayerArgs<'_>) -> TokenStream {
    let MergeLayerArgs {
        config_ident,
        krate,
        map_merge_logic,
        append_merge_logic,
        alias_supersessions,
    } = args;
    let non_object_guard = generate_non_object_guard(config_ident, krate);
    let canonicalizations = alias_supersession_tokens(krate, alias_supersessions);
    quote! {
        let provenance = layer.provenance();
        let path = layer.path().map(|p| p.to_owned());
        let value = layer.into_value();
        let mut map = match value {
            #krate::serde_json::Value::Object(map) => map,
            other => { #non_object_guard }
        };
        #( #canonicalizations )*
        #( #map_merge_logic )*
        #( #append_merge_logic )*
        if !map.is_empty() {
            #krate::declarative::merge_value(
                &mut self.value,
                #krate::serde_json::Value::Object(map),
            );
        }

        Ok(())
    }
}

/// Generate the `finish` method body.
///
/// Produces tokens that destructure the state, build an overlay with collected
/// append and map values, merge it into the final value, and deserialize.
///
/// The accumulator is normalized from `Null` to an empty object first. The
/// generated state derives `Default`, so `value` starts as
/// `serde_json::Value::Null`, and `merge_layer` skips empty maps rather than
/// seating the accumulator. A layer list that supplied no values at all —
/// which a prefixed, all-optional struct reaches whenever no environment
/// variable is set and no configuration file exists — therefore reached the
/// deserializer as `Null` and failed with `invalid type: null, expected struct
/// …`. `Null` cannot mean anything else here: a layer whose whole value is
/// `null` is rejected by the non-object guard in `merge_layer`.
pub(super) fn finish_tokens(
    state_ident: &syn::Ident,
    config_ident: &syn::Ident,
    krate: &TokenStream,
    collections: &FinishCollectionTokens<'_>,
) -> TokenStream {
    let append_destructured = collections.append_destructured;
    let map_destructured = collections.map_destructured;
    let append_inserts = collections.append_inserts;
    let map_inserts = collections.map_inserts;
    quote! {
        let #state_ident {
            mut value,
            program_label,
            #( #append_destructured, )*
            #( #map_destructured, )*
        } = self;
        let mut overlay = #krate::serde_json::Map::new();
        #( #append_inserts )*
        #( #map_inserts )*
        if !overlay.is_empty() {
            #krate::declarative::merge_value(
                &mut value,
                #krate::serde_json::Value::Object(overlay),
            );
        }
        if value.is_null() {
            value = #krate::serde_json::Value::Object(#krate::serde_json::Map::new());
        }
        // Every declared requirement must be present before deserialization,
        // so one error can name them all instead of Serde stopping at the
        // first. A caller that merges layers directly has no program label,
        // and the type name is a truthful fallback.
        let program = program_label
            .as_deref()
            .unwrap_or(stringify!(#config_ident));
        #krate::ensure_no_missing_required_values::<#config_ident>(
            &value,
            program,
        )?;
        #krate::declarative::from_value_merge(value)
    }
}
