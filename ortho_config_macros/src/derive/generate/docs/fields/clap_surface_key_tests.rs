//! Resolver tests for resettable and unknown clap spellings.

use super::resolve_clap_args;
use super::tests::declarations;

#[test]
fn a_reset_long_keeps_the_implicit_counter() {
    let (fields, attrs) = declarations(&quote::quote! {
        #[arg(long = None)]
        first: String,
        #[arg()]
        second: String
    });
    let resolved = resolve_clap_args(&fields, &attrs, false).expect("declarations should resolve");
    assert_eq!(
        resolved
            .get("first")
            .and_then(|value| value.positional.as_ref())
            .map(|value| value.index),
        Some(1),
        "long = None restores the first operand"
    );
    assert_eq!(
        resolved
            .get("second")
            .and_then(|value| value.positional.as_ref())
            .map(|value| value.index),
        Some(2),
        "the next operand advances the counter"
    );
}

#[test]
fn a_later_reset_keeps_the_implicit_counter() {
    let (fields, attrs) = declarations(&quote::quote! {
        #[arg(long, long(None))]
        first: String,
        #[arg()]
        second: String
    });
    let resolved = resolve_clap_args(&fields, &attrs, false).expect("declarations should resolve");
    assert_eq!(
        resolved
            .get("first")
            .and_then(|value| value.positional.as_ref())
            .map(|value| value.index),
        Some(1),
        "a reset after a bare long restores the first operand"
    );
    assert_eq!(
        resolved
            .get("second")
            .and_then(|value| value.positional.as_ref())
            .map(|value| value.index),
        Some(2),
        "the next operand advances the counter"
    );
}

#[test]
fn a_path_spelling_suppresses_later_indices() {
    let (fields, attrs) = declarations(&quote::quote! {
        #[arg(long = FLAG_NAME)]
        first: String,
        #[arg(value_name = "SECOND")]
        second: String
    });
    let resolved = resolve_clap_args(&fields, &attrs, false).expect("declarations should resolve");
    assert!(
        !resolved.contains_key("first"),
        "a path spelling publishes no CLI metadata"
    );
    assert!(
        resolved
            .get("second")
            .is_some_and(|value| value.is_unpublished),
        "a path may be a reset, so the later index cannot be assigned safely"
    );
}

#[test]
fn an_unknown_spelling_suppresses_later_indices() {
    let (fields, attrs) = declarations(&quote::quote! {
        #[arg(long = choose())]
        first: String,
        #[arg(value_name = "SECOND")]
        second: String
    });
    let resolved = resolve_clap_args(&fields, &attrs, false).expect("declarations should resolve");
    assert!(
        !resolved.contains_key("first"),
        "an unknown shape publishes no CLI metadata"
    );
    assert!(
        resolved
            .get("second")
            .is_some_and(|value| value.is_unpublished),
        "a later implicit index cannot be assigned safely"
    );
}

/// A literal `index(None)` restores the implicit counter.
#[test]
fn a_literal_index_reset_advances_the_counter() {
    let (fields, attrs) = declarations(&quote::quote! {
        #[arg(index(None))]
        first: String,
        #[arg()]
        second: String
    });
    let resolved =
        resolve_clap_args(&fields, &attrs, false, false).expect("declarations should resolve");
    assert_eq!(
        resolved
            .get("first")
            .and_then(|value| value.positional.as_ref())
            .map(|value| value.index),
        Some(1),
        "a reset index restores the first operand"
    );
    assert_eq!(
        resolved
            .get("second")
            .and_then(|value| value.positional.as_ref())
            .map(|value| value.index),
        Some(2),
        "the next operand advances the counter"
    );
}

/// An index expression that may be a reset suppresses later indices.
#[test]
fn an_unreadable_index_suppresses_later_indices() {
    let (fields, attrs) = declarations(&quote::quote! {
        #[arg(index = INDEX_CONST)]
        first: String,
        #[arg(value_name = "SECOND")]
        second: String
    });
    let resolved =
        resolve_clap_args(&fields, &attrs, false, false).expect("declarations should resolve");
    assert!(
        !resolved.contains_key("first"),
        "an unreadable index publishes no CLI metadata"
    );
    assert!(
        resolved
            .get("second")
            .is_some_and(|value| value.is_unpublished),
        "an index that may reset makes later implicit indices a guess"
    );
}
