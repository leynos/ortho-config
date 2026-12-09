//! Resolver tests for resettable, unknown, and trailing argument shapes.

use std::collections::HashMap;

use super::tests::declarations;
use super::*;

/// Resolves a declaration fragment with no container helpers.
fn resolve(fields: &proc_macro2::TokenStream) -> HashMap<String, ResolvedClapArg> {
    let (parsed_fields, attrs) = declarations(fields);
    resolve_clap_args(&parsed_fields, &attrs, false, false).expect("declarations should resolve")
}

/// Returns one argument's positional index.
fn index(resolved: &HashMap<String, ResolvedClapArg>, name: &str) -> Option<u16> {
    resolved
        .get(name)
        .and_then(|argument| argument.positional.as_ref())
        .map(|positional| positional.index)
}

/// Reports whether a resolved argument must stay unpublished.
fn is_unpublished(resolved: &HashMap<String, ResolvedClapArg>, name: &str) -> bool {
    resolved
        .get(name)
        .is_some_and(|argument| argument.is_unpublished)
}

/// Every readable reset restores the implicit counter.
#[test]
fn resets_restore_the_implicit_counter() {
    // An assignment reset.
    let assigned = resolve(&quote::quote! {
        #[arg(long = None)]
        first: String,
        #[arg()]
        second: String
    });
    assert_eq!(
        index(&assigned, "first"),
        Some(1),
        "long = None restores the first operand"
    );
    assert_eq!(
        index(&assigned, "second"),
        Some(2),
        "the next operand advances the counter"
    );

    // A later reset after a bare spelling.
    let later = resolve(&quote::quote! {
        #[arg(long, long(None))]
        first: String,
        #[arg()]
        second: String
    });
    assert_eq!(
        index(&later, "first"),
        Some(1),
        "a reset after a bare long restores the first operand"
    );
    assert_eq!(
        index(&later, "second"),
        Some(2),
        "the next operand advances the counter"
    );

    // A literal positional index reset.
    let reset_index = resolve(&quote::quote! {
        #[arg(index(None))]
        first: String,
        #[arg()]
        second: String
    });
    assert_eq!(
        index(&reset_index, "first"),
        Some(1),
        "a reset index restores the first operand"
    );
    assert_eq!(
        index(&reset_index, "second"),
        Some(2),
        "the next operand advances the counter"
    );
}

/// Shapes that may hide or reset a name suppress later implicit indices.
#[test]
fn unreadable_shapes_suppress_later_indices() {
    // A call expression standing in for a spelling.
    let call = resolve(&quote::quote! {
        #[arg(long = choose())]
        first: String,
        #[arg(value_name = "SECOND")]
        second: String
    });
    assert!(
        !call.contains_key("first"),
        "an unknown shape publishes no CLI metadata"
    );
    assert!(
        is_unpublished(&call, "second"),
        "a later implicit index cannot be assigned safely"
    );

    // A bare path that may be a reset.
    let path = resolve(&quote::quote! {
        #[arg(long = FLAG_NAME)]
        first: String,
        #[arg(value_name = "SECOND")]
        second: String
    });
    assert!(
        !path.contains_key("first"),
        "a path spelling publishes no CLI metadata"
    );
    assert!(
        is_unpublished(&path, "second"),
        "a path may be a reset, so the later index cannot be assigned safely"
    );

    // An index expression that may be an index or a reset.
    let index_expr = resolve(&quote::quote! {
        #[arg(index = INDEX_CONST)]
        first: String,
        #[arg(value_name = "SECOND")]
        second: String
    });
    assert!(
        !index_expr.contains_key("first"),
        "an unreadable index publishes no CLI metadata"
    );
    assert!(
        is_unpublished(&index_expr, "second"),
        "an index that may reset makes later implicit indices a guess"
    );
}
