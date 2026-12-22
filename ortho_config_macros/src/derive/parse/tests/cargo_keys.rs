//! Tests for the retired Cargo wrapper attribute keys.
//!
//! The two keys must be rejected in every syntactic form, with a diagnostic
//! that names the offending key and the supported alternative, and every other
//! unknown key must stay discarded so forward compatibility is unchanged.

use super::super::*;
use anyhow::{Result, anyhow, ensure};
use proptest::prelude::*;
use proptest::test_runner::{TestCaseError, TestRunner};
use rstest::rstest;
use std::cell::Cell;
use syn::{Attribute, DeriveInput, parse_quote};

/// Near misses the property generator mixes in explicitly.
///
/// These are the spellings a prefix match, a substring match or a case fold
/// would wrongly reject, including `CARGO_BIN` as written, which the lowercase
/// regex cannot produce.
const NEAR_MISSES: [&str; 5] = [
    "cargo",
    "cargo_bins",
    "cargo_subcommands",
    "my_cargo_bin",
    "CARGO_BIN",
];

/// Every struct-level key the parser recognises, including the retired keys.
///
/// The property must not draw a known key: several accept only a nested group
/// or boolean, so a string value would fail for a reason unrelated to the
/// forward-compatibility guarantee. `crate` is a keyword, and the `Ident` parse
/// filter also excludes it, but keeping it here documents the full key set.
const KNOWN_STRUCT_KEYS: [&str; 22] = [
    "about_id",
    "behavior",
    "behaviour",
    "bin_name",
    "cargo_bin",
    "cargo_subcommand",
    "crate",
    "discovery",
    "example",
    "headings",
    "link",
    "localization_base",
    "localized_default",
    "note",
    "output",
    "post_merge_hook",
    "precedence",
    "prefix",
    "profiles",
    "renderer",
    "synopsis_id",
    "windows",
];

/// Build the one attribute a case carries.
///
/// `parse_quote!` consumes the token stream, so the value is taken by value
/// even though the body only splices it.
#[expect(
    clippy::needless_pass_by_value,
    reason = "`syn::parse_quote!` interpolates the stream by value"
)]
fn attribute(tokens: proc_macro2::TokenStream) -> Attribute {
    syn::parse_quote!(#[ortho_config(#tokens)])
}

/// Build an attribute carrying one unknown key with a string value.
fn unknown_key_attribute(key: &str) -> Result<Attribute, TestCaseError> {
    let ident = syn::parse_str::<syn::Ident>(key).map_err(|err| {
        TestCaseError::fail(format!("`{key}` must be a valid identifier, got: {err}"))
    })?;
    Ok(parse_quote!(#[ortho_config(#ident = "ignored")]))
}

/// The keys must be rejected in every form, naming the key and the remedy.
///
/// Raw spellings (`r#cargo_bin`, `r#cargo_subcommand`) are included because
/// `Ident::to_string` keeps the `r#` prefix; the diagnostic must name the
/// canonical key without it.
#[rstest]
#[case::name_value(parse_quote!(cargo_subcommand = "demo"), "cargo_subcommand")]
#[case::list_form(parse_quote!(cargo_subcommand("demo")), "cargo_subcommand")]
#[case::bare(parse_quote!(cargo_subcommand), "cargo_subcommand")]
#[case::bin_name_value(parse_quote!(cargo_bin = "cargo-demo"), "cargo_bin")]
#[case::bin_list(parse_quote!(cargo_bin("cargo-demo")), "cargo_bin")]
#[case::bin_bare(parse_quote!(cargo_bin), "cargo_bin")]
#[case::raw_subcommand_value(parse_quote!(r#cargo_subcommand = "demo"), "cargo_subcommand")]
#[case::raw_subcommand_list(parse_quote!(r#cargo_subcommand("demo")), "cargo_subcommand")]
#[case::raw_subcommand_bare(parse_quote!(r#cargo_subcommand), "cargo_subcommand")]
#[case::raw_bin_value(parse_quote!(r#cargo_bin = "cargo-demo"), "cargo_bin")]
#[case::raw_bin_list(parse_quote!(r#cargo_bin("cargo-demo")), "cargo_bin")]
#[case::raw_bin_bare(parse_quote!(r#cargo_bin), "cargo_bin")]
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
        error.contains(&format!("unsupported attribute `{key}`")),
        "the diagnostic must name the canonical key `{key}`, got: {error}"
    );
    ensure!(
        !error.contains("r#"),
        "the diagnostic must not echo a raw-identifier prefix, got: {error}"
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

/// Every near miss is still discarded.
///
/// These are the spellings a prefix match, a substring match or a case fold
/// would wrongly reject, so they are pinned deterministically. The property
/// below generates spellings from the same family too, but a prefix, substring
/// or case-folding mistake would fail both the property and these cases.
#[rstest]
#[case::prefix("cargo")]
#[case::plural_sibling("cargo_bins")]
#[case::plural_key("cargo_subcommands")]
#[case::prefixed_sibling("my_cargo_bin")]
#[case::wrong_case("CARGO_BIN")]
fn near_misses_are_still_discarded(#[case] key: &str) -> Result<()> {
    let attr = unknown_key_attribute(key).map_err(|err| anyhow!("{err}"))?;
    parse_struct_attrs(&[attr])
        .map_err(|err| anyhow!("`{key}` must still be discarded, got: {err}"))?;
    Ok(())
}

/// Generates the identifiers the unknown-key property samples.
///
/// Broad names come from `"[a-z_][a-z0-9_]{0,24}"`, filtered through
/// `syn::parse_str::<syn::Ident>` so keywords and `_` are excluded, and must
/// not be a known struct-level key. The generator explicitly mixes in the
/// near misses a prefix, substring or case-folding bug would reject.
fn unknown_key_strategy() -> impl Strategy<Value = String> {
    let broad = "[a-z_][a-z0-9_]{0,24}"
        .prop_filter("a valid, non-keyword identifier", |key| {
            syn::parse_str::<syn::Ident>(key).is_ok()
        })
        .prop_filter(
            "an identifier that is not a known struct-level key",
            |key| !KNOWN_STRUCT_KEYS.contains(&key.as_str()),
        );
    let near_misses =
        proptest::sample::select(NEAR_MISSES.to_vec()).prop_map(std::borrow::ToOwned::to_owned);
    prop_oneof![broad, near_misses]
}

proptest! {
    #[test]
    fn other_unknown_keys_are_still_discarded(key in unknown_key_strategy()) {
        let attr = unknown_key_attribute(&key)?;
        // Assert on the error text rather than the `Result`, because
        // `StructAttrs` has no `Debug` implementation for an assertion to print.
        if let Err(error) = parse_struct_attrs(&[attr]) {
            prop_assert!(
                false,
                "`{}` must still be discarded, got: {}",
                key,
                error,
            );
        }
    }
}

/// Records how many property cases are near misses, as classification evidence.
///
/// The runner is deterministic, so the counts are reproducible; the assertions
/// keep both halves of the mix non-vacuous. The observed counts are recorded in
/// the `ExecPlan`'s verification evidence.
#[test]
#[expect(
    clippy::print_stderr,
    reason = "the classification counts are the evidence recorded in the ExecPlan"
)]
fn near_miss_property_mix_is_classified() -> Result<()> {
    let mut runner = TestRunner::deterministic();
    let total_cases = runner.config().cases;
    let near_miss_cases = Cell::new(0u32);
    let ordinary_cases = Cell::new(0u32);
    runner
        .run(&unknown_key_strategy(), |key| {
            if NEAR_MISSES.contains(&key.as_str()) {
                near_miss_cases.set(near_miss_cases.get() + 1);
            } else {
                ordinary_cases.set(ordinary_cases.get() + 1);
            }
            let attr = unknown_key_attribute(&key)?;
            parse_struct_attrs(&[attr]).map(|_| ()).map_err(|err| {
                TestCaseError::fail(format!("`{key}` must still be discarded, got: {err}"))
            })
        })
        .map_err(|err| anyhow!("the classification run failed: {err}"))?;

    eprintln!(
        "near_miss_cases={} ordinary_cases={} total_cases={total_cases}",
        near_miss_cases.get(),
        ordinary_cases.get(),
    );
    ensure!(
        near_miss_cases.get() > 0,
        "the generator must sample near misses; got 0 of {total_cases}"
    );
    ensure!(
        ordinary_cases.get() > 0,
        "the generator must sample ordinary unknown keys; got 0 of {total_cases}"
    );
    ensure!(
        near_miss_cases.get() + ordinary_cases.get() == total_cases,
        "every generated case must be classified; got {} of {total_cases}",
        near_miss_cases.get() + ordinary_cases.get()
    );
    Ok(())
}

/// A rejected key after an earlier valid key still reports its own error.
///
/// The parser visits keys in order, so an earlier `prefix` must not hide the
/// retired key behind a later syntax complaint.
#[test]
fn rejection_after_an_earlier_key_names_the_cargo_key() {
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
