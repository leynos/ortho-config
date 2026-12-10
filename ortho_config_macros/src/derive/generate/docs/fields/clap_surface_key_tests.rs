//! Resolver tests for resettable, unknown, and trailing argument shapes.

use std::collections::HashMap;

use super::test_support::declarations;
use super::*;

/// Resolves a declaration fragment with no container helpers.
fn resolve(fields: &proc_macro2::TokenStream) -> HashMap<String, ResolvedClapArg> {
    resolve_with(fields, &ClapTrailingVarArg::Absent)
}

/// Resolves a declaration fragment with a container trailing setting.
fn resolve_with(
    fields: &proc_macro2::TokenStream,
    setting: &ClapTrailingVarArg,
) -> HashMap<String, ResolvedClapArg> {
    let (parsed_fields, attrs) = declarations(fields);
    resolve_clap_args(&parsed_fields, &attrs, false, setting).expect("declarations should resolve")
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

/// A container-level `trailing_var_arg` makes the last operand greedy.
#[test]
fn container_trailing_var_arg_marks_the_highest_operand() {
    let resolved = resolve_with(
        &quote::quote! {
            #[arg(long)]
            verbose: bool,
            args: Vec<String>,
        },
        &ClapTrailingVarArg::Literal(true),
    );
    let args = resolved.get("args").expect("the operand should resolve");
    let positional = args
        .positional
        .as_ref()
        .expect("args should be a positional operand");
    assert!(
        matches!(positional.var_arg, VarArg::Literal(true)),
        "the container setting makes the last operand consume trailing values"
    );
    let verbose = resolved.get("verbose").expect("the flag should resolve");
    assert!(
        verbose.positional.is_none(),
        "a named flag is not an operand"
    );
}

/// An unreadable operand above the published ones owns the container setting.
#[test]
fn container_trailing_var_arg_skips_an_unreadable_greedy_operand() {
    let resolved = resolve_with(
        &quote::quote! {
            #[arg(value_name = "ARGS")]
            args: Vec<String>,
            #[arg(value_name = CONST_NAME)]
            other: String,
        },
        &ClapTrailingVarArg::Literal(true),
    );
    let args = resolved
        .get("args")
        .expect("the readable operand should resolve");
    let positional = args
        .positional
        .as_ref()
        .expect("args should be a positional operand");
    assert!(
        matches!(positional.var_arg, VarArg::Literal(false)),
        "an unreadable operand after args receives clap's trailing setting"
    );
    assert!(
        !resolved.contains_key("other"),
        "the unreadable operand publishes no CLI metadata"
    );
}

/// A published operand above a hidden one is clap's greedy operand.
#[test]
fn container_trailing_var_arg_reaches_a_later_published_operand() {
    let resolved = resolve_with(
        &quote::quote! {
            #[arg(value_name = CONST_NAME)]
            other: String,
            #[arg(value_name = "ARGS")]
            args: Vec<String>,
        },
        &ClapTrailingVarArg::Literal(true),
    );
    let args = resolved
        .get("args")
        .expect("the readable operand should resolve");
    let positional = args
        .positional
        .as_ref()
        .expect("args should be a positional operand");
    assert!(
        matches!(positional.var_arg, VarArg::Literal(true)),
        "the published operand is clap's last positional"
    );
}

/// An expression setting is carried into the generated metadata.
#[test]
fn container_trailing_var_arg_keeps_an_expression() {
    let resolved = resolve_with(
        &quote::quote! {
            #[arg(long)]
            verbose: bool,
            args: Vec<String>,
        },
        &ClapTrailingVarArg::Expression(Box::new(syn::parse_quote!(TRAILING))),
    );
    let args = resolved.get("args").expect("the operand should resolve");
    let positional = args
        .positional
        .as_ref()
        .expect("args should be a positional operand");
    assert_eq!(
        positional.var_arg.tokens().to_string(),
        "TRAILING",
        "the generated metadata should evaluate the container expression"
    );
}
