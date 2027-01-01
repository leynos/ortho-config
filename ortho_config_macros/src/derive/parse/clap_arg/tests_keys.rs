//! Tests for clap keys whose values need extra interpretation.
//!
//! These cover resettable spellings, `value_names`, and `raw`, which the
//! documentation derive reads differently from an ordinary literal key.

use rstest::rstest;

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
fn a_spelling_path_leaves_the_shape_unknown() {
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
        "an unknown spelling is not documented as an operand"
    );
    assert!(
        decl.suppresses_indices,
        "a path may be a reset, so later indices cannot be assigned safely"
    );
}

#[rstest]
#[case::long_call(quote::quote! { #[arg(long = choose())] first: String })]
#[case::short_path(quote::quote! { #[arg(short = SHORT_NAME)] first: String })]
#[case::short_call(quote::quote! { #[arg(short = choose())] first: String })]
fn an_unknown_spelling_suppresses_later_indices(#[case] field: proc_macro2::TokenStream) {
    let decl = declaration(&field);
    assert!(
        decl.suppresses_indices,
        "an unknown spelling must suppress later indices"
    );
}

#[test]
fn a_literal_index_reset_is_not_an_explicit_index() {
    let decl = declaration(&quote::quote! {
        #[arg(index(None))]
        first: String
    });
    assert!(
        !decl.has_explicit_index,
        "a reset index restores the implicit counter"
    );
    assert!(
        decl.positional.is_some(),
        "the reset field is an ordinary operand"
    );
    assert!(
        !decl.suppresses_indices,
        "a literal reset leaves later indices readable"
    );
}

#[test]
fn an_unreadable_index_suppresses_later_indices() {
    let decl = declaration(&quote::quote! {
        #[arg(index = SOME_INDEX)]
        first: String
    });
    assert!(
        decl.suppresses_indices,
        "an index expression that may reset makes later indices a guess"
    );
}

#[test]
fn a_custom_value_parser_is_recorded() {
    let decl = declaration(&quote::quote! {
        #[arg(long, value_parser = parse_toggle)]
        enabled: bool
    });
    assert!(
        decl.has_custom_value_parser,
        "a custom value_parser replaces clap's default and hides its literals"
    );
}

#[test]
fn a_later_key_replaces_an_earlier_spelling_state() {
    let reset = declaration(&quote::quote! {
        #[arg(long, long(None))]
        input: String
    });
    assert!(
        reset.long.is_none() && reset.positional.is_some(),
        "a reset after a bare long restores the operand"
    );

    let reset_unknown = declaration(&quote::quote! {
        #[arg(long = FLAG_NAME, long = None)]
        input: String
    });
    assert!(
        !reset_unknown.suppresses_indices && reset_unknown.positional.is_some(),
        "a later reset clears an earlier unknown spelling"
    );

    let remaining = declaration(&quote::quote! {
        #[arg(long, short, short(None))]
        input: String
    });
    assert_eq!(
        remaining.long.as_deref(),
        Some("input"),
        "resetting short leaves the long spelling in place"
    );
    assert!(
        remaining.positional.is_none(),
        "a remaining long spelling keeps the argument named"
    );
}

#[test]
fn a_later_spelling_replaces_an_earlier_reset() {
    let decl = declaration(&quote::quote! {
        #[arg(long(None), long)]
        input: String
    });
    assert_eq!(
        decl.long.as_deref(),
        Some("input"),
        "a later bare long names the argument again"
    );
    assert!(
        decl.positional.is_none(),
        "a named argument is not an operand"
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

    let single_value = declaration(&quote::quote! {
        #[arg(num_args = 1, raw = true, value_name = "ARGS")]
        args: Vec<String>
    });
    assert!(
        !single_value
            .positional
            .expect("raw declares a positional")
            .variadic,
        "an earlier num_args keeps its single-value arity"
    );
}

/// Default declarations must leave clap choice visibility unchanged.
#[rstest]
#[case::arg(quote::quote!(#[arg(long, hide_possible_values = true)]), true)]
#[case::clap(quote::quote!(#[clap(short, hide_possible_values = false)]), false)]
#[case::arg_default(quote::quote!(#[arg(long, default_value = "x", hide_possible_values = false)]), false)]
#[case::clap_default(quote::quote!(#[clap(short, default_value = "x", hide_possible_values = true)]), true)]
fn possible_value_visibility_is_independent_of_defaults(
    #[case] attribute: proc_macro2::TokenStream,
    #[case] hidden: bool,
) {
    let decl = declaration(&quote::quote! { #attribute input: String });
    assert_eq!(
        decl.hide_possible_values, hidden,
        "visibility should follow the explicit toggle in {attribute}"
    );
}
