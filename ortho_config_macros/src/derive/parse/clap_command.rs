//! Parsing for container-level clap command attributes.
//!
//! These helpers read the `#[command(...)]`/`#[clap(...)]` attributes on a
//! struct or enum variant. An expression the derive cannot resolve statically
//! is ignored, or carried into the generated metadata so the documentation
//! evaluates the same value clap does, rather than rejected: clap accepts
//! values only the expanded program can evaluate.

use super::ClapRenameAll;
use super::clap_attrs::{consume_unknown_meta, is_clap_command_attribute};

/// Reads a clap key's argument from either `= expr` or `(expr)`.
///
/// clap accepts both spellings, and its method-call form accepts a trailing
/// comma. The parenthesized form always consumes its group, then reports the
/// content only when it parses as exactly one expression, so an unrelated
/// multi-argument method is ignored rather than turned into a derive error.
pub(super) fn clap_argument(
    meta: &syn::meta::ParseNestedMeta<'_>,
) -> syn::Result<Option<syn::Expr>> {
    if meta.input.peek(syn::Token![=]) {
        return Ok(Some(meta.value()?.parse()?));
    }
    if meta.input.peek(syn::token::Paren) {
        let content;
        syn::parenthesized!(content in meta.input);
        let arguments =
            syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated(&content)?;
        if arguments.len() != 1 {
            return Ok(None);
        }
        return Ok(arguments.into_iter().next());
    }
    Ok(None)
}

/// Reads the string literal a clap key argument spells, when it is literal.
pub(super) fn literal_string(expression: Option<syn::Expr>) -> Option<syn::LitStr> {
    match expression {
        Some(syn::Expr::Lit(literal)) => match literal.lit {
            syn::Lit::Str(value) => Some(value),
            _ => None,
        },
        _ => None,
    }
}

/// Visits the argument of every `key` in the container's command attrs.
///
/// Unrelated keys are consumed without interpretation. A key written without a
/// value is reported as `None`; a key whose value is an expression is reported
/// as written so the caller can decide whether to interpret or ignore it, since
/// clap accepts expressions the derive cannot resolve statically.
fn for_each_command_argument(
    attrs: &[syn::Attribute],
    key: &str,
    mut visit: impl FnMut(Option<syn::Expr>),
) -> syn::Result<()> {
    for attr in attrs.iter().filter(|attr| is_clap_command_attribute(attr)) {
        let syn::Meta::List(_) = &attr.meta else {
            continue;
        };
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident(key) {
                return consume_unknown_meta(&meta);
            }
            visit(clap_argument(&meta)?);
            Ok(())
        })?;
    }
    Ok(())
}

/// Reads the container's `#[command(rename_all = "...")]` casing rule.
///
/// An unknown casing is ignored so the derive keeps clap's default rather than
/// rejecting a declaration clap may interpret differently.
pub(crate) fn clap_rename_all(attrs: &[syn::Attribute]) -> syn::Result<ClapRenameAll> {
    let mut rename_all = ClapRenameAll::default();
    for_each_command_argument(attrs, "rename_all", |argument| {
        let Some(syn::Expr::Lit(literal)) = argument else {
            return;
        };
        let syn::Lit::Str(value) = literal.lit else {
            return;
        };
        if let Some(parsed) = ClapRenameAll::parse(&value.value()) {
            rename_all = parsed;
        }
    })?;
    Ok(rename_all)
}

/// The container's `#[command(trailing_var_arg = ...)]` setting.
#[derive(Clone, Default)]
pub(crate) enum ClapTrailingVarArg {
    /// No key was declared, so clap leaves the setting disabled.
    #[default]
    Absent,
    /// A literal boolean, or a bare key clap reads as `true`.
    Literal(bool),
    /// An expression clap evaluates when it builds the command.
    ///
    /// The generated documentation evaluates the same expression, so it
    /// describes the operand clap actually treats as greedy.
    Expression(Box<syn::Expr>),
}

impl From<bool> for ClapTrailingVarArg {
    fn from(enabled: bool) -> Self {
        Self::Literal(enabled)
    }
}

/// Reads the container's `#[command(trailing_var_arg = ...)]` setting.
///
/// clap applies the setting to the positional argument with the highest index.
/// An expression is preserved for the generated metadata because the derive
/// cannot evaluate it; recording a default `false` would publish the wrong
/// operand ordering whenever the expression is `true`.
pub(crate) fn clap_trailing_var_arg(attrs: &[syn::Attribute]) -> syn::Result<ClapTrailingVarArg> {
    let mut setting = ClapTrailingVarArg::Absent;
    for_each_command_argument(attrs, "trailing_var_arg", |argument| {
        setting = match argument {
            None => ClapTrailingVarArg::Literal(true),
            Some(syn::Expr::Lit(literal)) => match literal.lit {
                syn::Lit::Bool(value) => ClapTrailingVarArg::Literal(value.value),
                // A non-boolean literal is clap's own type error, not a
                // documentation decision.
                _ => return,
            },
            Some(expression) => ClapTrailingVarArg::Expression(Box::new(expression)),
        };
    })?;
    Ok(setting)
}

/// Parse a clap command `name = "..."` override from an enum variant.
///
/// Both `name = "..."` and `name("...")` are accepted. Unlike the struct-level
/// command name, a variant name must resolve statically: the selector derives
/// its runtime label and identifiers from it, so a non-literal value is
/// rejected rather than silently replaced by a guess.
pub(crate) fn clap_variant_name(variant: &syn::Variant) -> syn::Result<Option<syn::LitStr>> {
    let mut name = None;
    for attr in variant
        .attrs
        .iter()
        .filter(|attr| is_clap_command_attribute(attr))
    {
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("name") {
                return consume_unknown_meta(&meta);
            }
            let expression = clap_argument(&meta)?.ok_or_else(|| {
                syn::Error::new_spanned(&meta.path, "clap command `name` requires a value")
            })?;
            let literal = literal_string(Some(expression)).ok_or_else(|| {
                syn::Error::new_spanned(&meta.path, "clap command `name` must be a string literal")
            })?;
            name = Some(literal);
            Ok(())
        })?;
    }
    Ok(name)
}
