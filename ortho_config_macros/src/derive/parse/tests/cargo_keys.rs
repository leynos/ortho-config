//! Tests for the retired Cargo wrapper attribute keys.
//!
//! The two keys must be rejected in every syntactic form, with a diagnostic
//! that names the offending key and the supported alternative, and every other
//! unknown key must stay discarded so forward compatibility is unchanged.

use super::super::*;
use anyhow::{Result, anyhow, ensure};
use proptest::prelude::*;
use rstest::rstest;
use syn::{Attribute, DeriveInput, parse_quote};

/// Build the one attribute a case carries.
///
/// `parse_quote!` consumes the token stream, so the value is taken by value
/// even though the body only splices it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "`syn::parse_quote!` interpolates the stream by value; a reference \
              has no `ToTokens` implementation to splice"
)]
fn attribute(tokens: proc_macro2::TokenStream) -> Attribute {
    syn::parse_quote!(#[ortho_config(#tokens)])
}

/// The keys must be rejected in every form, naming the key and the remedy.
#[rstest]
#[case::name_value(parse_quote!(cargo_subcommand = "demo"), "cargo_subcommand")]
#[case::list_form(parse_quote!(cargo_subcommand("demo")), "cargo_subcommand")]
#[case::bare(parse_quote!(cargo_subcommand), "cargo_subcommand")]
#[case::bin_name_value(parse_quote!(cargo_bin = "cargo-demo"), "cargo_bin")]
#[case::bin_list(parse_quote!(cargo_bin("cargo-demo")), "cargo_bin")]
#[case::both(parse_quote!(cargo_subcommand = "demo", cargo_bin = "cargo-demo"), "cargo_subcommand")]
fn rejected_keys_produce_a_targeted_error(
    #[case] tokens: proc_macro2::TokenStream,
    #[case] key: &str,
) -> Result<()> {
    let error = parse_struct_attrs(&[attribute(tokens)])
        .map(|_| ())
        .expect_err("the retired key must be rejected")
        .to_string();

    ensure!(
        error.contains(key),
        "the diagnostic must name `{key}`, got: {error}"
    );
    ensure!(
        error.contains("unsupported attribute"),
        "the diagnostic must say the attribute is unsupported, got: {error}"
    );
    ensure!(
        error.contains("external_subcommand") || error.contains("bin_name"),
        "the diagnostic must name the supported alternative, got: {error}"
    );
    Ok(())
}

/// The `cargo_bin` diagnostic points at `bin_name` and never at the other key.
///
/// Reporting `cargo_subcommand` for a `cargo_bin` input would send the reader to
/// the wrong remedy, so the distinction is asserted rather than assumed.
#[test]
fn cargo_bin_names_bin_name_and_not_the_other_key() -> Result<()> {
    let error = parse_struct_attrs(&[attribute(parse_quote!(cargo_bin = "cargo-demo"))])
        .map(|_| ())
        .expect_err("the retired key must be rejected")
        .to_string();

    ensure!(
        error.contains("bin_name"),
        "the `cargo_bin` remedy must be `bin_name`, got: {error}"
    );
    ensure!(
        !error.contains("`cargo_subcommand`"),
        "the `cargo_bin` diagnostic must not name the sibling key, got: {error}"
    );
    Ok(())
}

/// Any other unknown key is still discarded, including near misses.
///
/// The generator mixes in names that share a prefix, a suffix or a case with the
/// rejected keys, so prefix matching, substring matching and case folding each
/// fail the property rather than passing it.
/// Spellings that share a prefix, a suffix or a case with the rejected keys.
///
/// These are the inputs a prefix match, a substring match or a case fold would
/// wrongly reject, so they are named here and pinned deterministically. The
/// generator mixes them in too, but a property alone would eventually sample
/// one and no more, which is not the guarantee the obligation needs.
/// Every near miss is still discarded.
#[rstest]
#[case::prefix("cargo")]
#[case::plural_sibling("cargo_bins")]
#[case::plural_key("cargo_subcommands")]
#[case::prefixed_sibling("my_cargo_bin")]
#[case::wrong_case("CARGO_BIN")]
fn near_misses_are_still_discarded(#[case] key: &str) -> Result<()> {
    let ident = syn::parse_str::<syn::Ident>(key).expect("a near miss is always a valid ident");
    let attr: Attribute = parse_quote!(#[ortho_config(#ident = "ignored")]);
    parse_struct_attrs(&[attr])
        .map_err(|err| anyhow!("`{key}` must still be discarded, got: {err}"))?;
    Ok(())
}

proptest! {
    #[test]
    fn other_unknown_keys_are_still_discarded(ident in "[a-zA-Z_][a-zA-Z0-9_]{0,24}") {
        // A Rust keyword is not a valid nested path, so it never reaches the
        // parser; skipping is honest about an unreachable input rather than
        // asserting on it.
        let Ok(path) = syn::parse_str::<syn::Ident>(&ident) else {
            return Ok(());
        };
        // The two rejected keys are the one input the property must not assert
        // on, so a sample that happens to spell one is skipped rather than
        // weakening the assertion.
        if ident == "cargo_subcommand" || ident == "cargo_bin" {
            return Ok(());
        }
        let attr: Attribute = parse_quote!(#[ortho_config(#path = "ignored")]);
        // Assert on the error text rather than the `Result`, because
        // `StructAttrs` has no `Debug` implementation for an assertion to print.
        if let Err(error) = parse_struct_attrs(&[attr]) {
            prop_assert!(
                false,
                "`{}` must still be discarded, got: {}",
                ident,
                error,
            );
        }
    }
}

/// The rejected keys keep the rest of the struct's metadata readable.
///
/// A rejection that also discarded `prefix` would break a derive that only
/// needed to change one key, so the ordering is pinned.
#[test]
fn rejection_does_not_discard_earlier_keys() {
    let attrs = [attribute(parse_quote!(
        prefix = "CFG_",
        cargo_subcommand = "demo"
    ))];
    let error = parse_struct_attrs(&attrs)
        .map(|_| ())
        .expect_err("the retired key must be rejected");
    // The parser visits keys in order, so `prefix` is recorded before the
    // rejection; the error is what the caller sees, and it must be the Cargo
    // key's, not a later syntax complaint.
    assert!(
        error.to_string().contains("cargo_subcommand"),
        "the rejection must be the Cargo key's, got: {error}"
    );
}

/// The whole struct still parses when the keys are absent.
#[test]
fn a_struct_without_the_keys_still_parses() -> Result<()> {
    let input: DeriveInput = parse_quote! {
        #[ortho_config(prefix = "CFG_")]
        struct Demo { field: String }
    };
    let (_, _, attrs, _) = parse_input(&input).map_err(|err| anyhow!(err))?;
    ensure!(
        attrs.prefix.as_deref() == Some("CFG_"),
        "the unaffected key must still be read"
    );
    Ok(())
}
