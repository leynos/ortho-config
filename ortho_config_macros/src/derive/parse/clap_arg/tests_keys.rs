//! Tests for clap keys whose values need extra interpretation.
//!
//! These cover resettable spellings, `value_names`, and `raw`, which the
//! documentation derive reads differently from an ordinary literal key.

use super::declaration;

#[test]
fn long_and_short_resets_restore_a_positional() {
    let long_reset = declaration(&quote::quote! {
        #[arg(long = None)]
        input: String
    });
    assert!(
        long_reset.long.is_none() && long_reset.positional.is_some(),
        "long = None should reset the spelling and keep the operand"
    );
    assert!(
        !long_reset.is_unreadable,
        "an explicit reset is a readable declaration"
    );

    let short_reset = declaration(&quote::quote! {
        #[arg(short = None)]
        input: String
    });
    assert!(
        short_reset.short.is_none() && short_reset.positional.is_some(),
        "short = None should reset the spelling and keep the operand"
    );
}

#[test]
fn some_spellings_are_read_from_the_wrapper() {
    let long = declaration(&quote::quote! {
        #[arg(long = Some("check"))]
        check: Option<String>
    });
    assert_eq!(
        long.long.as_deref(),
        Some("check"),
        "Some(literal) should supply the long spelling"
    );
    assert!(!long.is_unreadable, "a literal Some is readable");

    let short = declaration(&quote::quote! {
        #[arg(short = Some('c'))]
        check: Option<String>
    });
    assert_eq!(
        short.short,
        Some('c'),
        "Some(literal) should supply the short spelling"
    );
}

#[test]
fn a_spelling_path_is_named_but_unreadable() {
    let decl = declaration(&quote::quote! {
        #[arg(long = FLAG_NAME)]
        check: Option<String>
    });
    assert!(
        decl.is_unreadable && decl.long.is_none(),
        "a path spelling cannot be read literally"
    );
    assert!(
        decl.positional.is_none(),
        "a path spelling still names a flag"
    );
    assert!(
        !decl.suppresses_indices,
        "a path is a named spelling, not an unknown shape"
    );
}

#[test]
fn an_unknown_spelling_suppresses_later_indices() {
    let decl = declaration(&quote::quote! {
        #[arg(long = choose())]
        first: String
    });
    assert!(
        decl.suppresses_indices,
        "an expression whose shape is unknown must suppress later indices"
    );
}

#[test]
fn value_names_accept_a_single_placeholder() {
    let single = declaration(&quote::quote! {
        #[arg(long, value_names = ["SOURCE"])]
        input: String
    });
    assert_eq!(
        single.value_name, "SOURCE",
        "a single value_names entry should supply the placeholder"
    );
    assert!(
        !single.is_unreadable,
        "a single literal placeholder is representable"
    );

    let multiple = declaration(&quote::quote! {
        #[arg(long, value_names = ["SOURCE", "DEST"])]
        input: String
    });
    assert!(
        multiple.is_unreadable,
        "the IR cannot represent two placeholders"
    );
}

#[test]
fn raw_implies_last_and_an_open_value_count() {
    let raw = declaration(&quote::quote! {
        #[arg(raw = true, value_name = "ARGS")]
        args: Vec<String>
    });
    let positional = raw.positional.expect("raw declares a positional");
    assert!(positional.last, "raw implies last");
    assert!(positional.variadic, "raw accepts several values");

    let overridden = declaration(&quote::quote! {
        #[arg(raw = true, last = false, value_name = "ARGS")]
        args: Vec<String>
    });
    assert!(
        !overridden
            .positional
            .expect("raw declares a positional")
            .last,
        "a later last key overrides raw"
    );
}
