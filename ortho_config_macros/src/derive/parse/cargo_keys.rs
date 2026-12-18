//! Rejection of the retired Cargo wrapper attribute keys.
//!
//! Design §4.17 once floated `#[ortho_config(cargo_subcommand = "…",
//! cargo_bin = "…")]` as a candidate syntax for generating a Cargo
//! external-subcommand wrapper. Roadmap item 8.3.3 evaluated it and rejected it
//! (ADR-0038), but the keys were publicized first, so a reader who copies them
//! gets no wrapper and no warning: `parse_struct_attrs` discards unknown keys
//! for forward compatibility.
//!
//! These two keys are therefore rejected with a diagnostic that names the
//! supported alternative. Every other unknown struct-level key stays discarded,
//! so the forward-compatibility guarantee is unchanged.
//!
//! The module owns only the Cargo wrapper keys the ADR retires. Its only
//! permitted caller is the `_` arm of [`parse_struct_attrs`], and other
//! rejected keys stay with their own key families (`behavior` in
//! `doc_attrs.rs`, `localized_default` in `localization.rs`).
//!
//! [`parse_struct_attrs`]: super::struct_attrs::parse_struct_attrs

use syn::ext::IdentExt;
use syn::meta::ParseNestedMeta;

/// Returns the rejection for a retired Cargo wrapper key, if `meta` names one.
///
/// Returns `None` for every other key, so the caller can fall through to
/// `discard_unknown`.
///
/// The key is compared in its unraw form: a writer can spell the retired key
/// as `r#cargo_bin`, which `Ident::to_string` renders with the `r#` prefix.
/// Normalizing keeps that spelling a targeted error rather than letting it fall
/// through to `discard_unknown`, and the diagnostic names the canonical key.
pub(super) fn rejected_cargo_key_error(meta: &ParseNestedMeta<'_>) -> Option<syn::Error> {
    let key = meta.path.get_ident()?.unraw().to_string();
    let remedy = match key.as_str() {
        "cargo_subcommand" => concat!(
            "wrap the parser with `ortho_config::cargo::external_subcommand`, or ",
            "use the derive template in the user's guide",
        ),
        "cargo_bin" => concat!(
            "to set the documented binary name, use `bin_name`; to build the ",
            "wrapper, see `ortho_config::cargo::external_subcommand`",
        ),
        _ => return None,
    };
    let message = format!(
        concat!(
            "unsupported attribute `{key}`: OrthoConfig does not support Cargo ",
            "subcommand wrapper attributes; {remedy}",
        ),
        key = key,
        remedy = remedy,
    );
    Some(syn::Error::new_spanned(&meta.path, message))
}
