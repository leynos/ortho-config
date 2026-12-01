//! Literal parsing helpers for derive attributes.

use syn::{Lit, LitStr};

/// Parses a literal from a field attribute using `extractor`.
///
/// # Examples
///
/// ```ignore
/// # use syn::meta::ParseNestedMeta;
/// # use syn::{Lit, LitStr};
/// # fn demo(meta: &ParseNestedMeta) -> syn::Result<()> {
/// let s: LitStr = parse_lit(meta, "cli_long", |lit| match lit {
///     Lit::Str(s) => Some(s),
///     _ => None,
/// })?;
/// # Ok(())
/// # }
/// ```
fn parse_lit<T, F>(
    meta: &syn::meta::ParseNestedMeta,
    key: &str,
    extractor: F,
) -> Result<T, syn::Error>
where
    F: FnOnce(Lit) -> Option<T>,
{
    let literal = meta.value()?.parse::<Lit>()?;
    let span = literal.span();
    extractor(literal).ok_or_else(|| {
        let type_name = std::any::type_name::<T>()
            .rsplit("::")
            .next()
            .unwrap_or("literal")
            .to_lowercase();
        let display_type = match type_name.as_str() {
            "litstr" => "string",
            other => other,
        };
        syn::Error::new(span, format!("{key} must be a {display_type}"))
    })
}

/// Parses a string literal from a field attribute.
///
/// # Examples
///
/// ```rust,ignore
/// // Build a synthetic attribute and visit its nested meta so we can call into
/// // the parsing helper in this crate. The nightly-2025-09-16 toolchain that
/// // backs this repository currently ICEs when compiling the snippet, so the
/// // example is marked `ignore` until the regression is fixed.
/// use syn::Attribute;
/// let attr: Attribute = syn::parse_quote!(#[ortho_config(cli_long = "name")]);
/// attr.parse_nested_meta(|meta| {
///     let s = ortho_config_macros::__doc_lit_str(&meta, "cli_long")?;
///     assert_eq!(s.value(), "name");
///     Ok(())
/// }).expect("attr parsing should succeed in this doctest");
/// ```
pub(crate) fn lit_str(meta: &syn::meta::ParseNestedMeta, key: &str) -> Result<LitStr, syn::Error> {
    parse_lit(meta, key, |lit| match lit {
        Lit::Str(s) => Some(s),
        _ => None,
    })
}

/// Parses a character literal from a field attribute.
///
/// # Examples
///
/// ```rust,ignore
/// # use syn::meta::ParseNestedMeta;
/// # fn demo(meta: &ParseNestedMeta) -> syn::Result<()> {
/// let c = lit_char(meta, "cli_short")?;
/// assert_eq!(c, 'n');
/// # Ok(())
/// # }
/// ```
pub(crate) fn lit_char(meta: &syn::meta::ParseNestedMeta, key: &str) -> Result<char, syn::Error> {
    parse_lit(meta, key, |lit| match lit {
        Lit::Char(c) => Some(c.value()),
        _ => None,
    })
}

/// Parses a boolean literal from a field attribute.
///
/// # Examples
///
/// ```rust,ignore
/// # use syn::meta::ParseNestedMeta;
/// # fn demo(meta: &ParseNestedMeta) -> syn::Result<()> {
/// let b = lit_bool(meta, "enabled")?;
/// assert!(b);
/// # Ok(())
/// # }
/// ```
pub(crate) fn lit_bool(meta: &syn::meta::ParseNestedMeta, key: &str) -> Result<bool, syn::Error> {
    parse_lit(meta, key, |lit| match lit {
        Lit::Bool(b) => Some(b.value),
        _ => None,
    })
}

/// The literal type a spelling override expects.
///
/// Carries the wording for diagnostics, so the shared parser below takes one
/// string argument (the key) rather than two and both spellings read the same
/// error text.
#[derive(Clone, Copy)]
enum SpellingLiteral {
    /// A string literal, as used by `cli_long`.
    Str,
    /// A character literal, as used by `cli_short`.
    Char,
}

impl SpellingLiteral {
    /// The noun phrase this literal type is called in diagnostics.
    const fn describe(self) -> &'static str {
        match self {
            Self::Str => "a string literal",
            Self::Char => "a character literal",
        }
    }
}

/// Parses a string literal, or the literal `false` meaning "derive nothing".
///
/// `Some(value)` is the declared spelling and `None` is the opt-out. `true` is
/// rejected because it names no spelling: the way to derive the flag is to
/// omit the key, and saying so explicitly keeps a guess such as
/// `cli_long = true` from reading as an accepted opt-in.
///
/// # Examples
///
/// ```rust,ignore
/// # use syn::meta::ParseNestedMeta;
/// # fn demo(meta: &ParseNestedMeta) -> syn::Result<()> {
/// // `cli_long = "name"` yields the spelling; `cli_long = false` yields none.
/// assert!(matches!(lit_str_or_false(meta, "cli_long")?, Some(_)));
/// # Ok(())
/// # }
/// ```
pub(crate) fn lit_str_or_false(
    meta: &syn::meta::ParseNestedMeta,
    key: &str,
) -> Result<Option<String>, syn::Error> {
    lit_or_false(meta, key, SpellingLiteral::Str, |literal| match literal {
        Lit::Str(value) => Some(value.value()),
        _ => None,
    })
}

/// Parses a character literal, or the literal `false` meaning "derive nothing".
///
/// Mirrors [`lit_str_or_false`], including the rejection of `true`.
///
/// # Examples
///
/// ```rust,ignore
/// # use syn::meta::ParseNestedMeta;
/// # fn demo(meta: &ParseNestedMeta) -> syn::Result<()> {
/// // `cli_short = 'x'` yields the character; `cli_short = false` yields none.
/// assert!(lit_char_or_false(meta, "cli_short")?.is_none());
/// # Ok(())
/// # }
/// ```
pub(crate) fn lit_char_or_false(
    meta: &syn::meta::ParseNestedMeta,
    key: &str,
) -> Result<Option<char>, syn::Error> {
    lit_or_false(meta, key, SpellingLiteral::Char, |literal| match literal {
        Lit::Char(value) => Some(value.value()),
        _ => None,
    })
}

/// Parses one literal of `kind`, treating `false` as the opt-out.
///
/// The two spellings share this body so their diagnostics cannot drift: a
/// wrong literal type and `true` are both reported at the offending token with
/// the same wording, differing only in the literal noun.
fn lit_or_false<T>(
    meta: &syn::meta::ParseNestedMeta,
    key: &str,
    kind: SpellingLiteral,
    extract: impl FnOnce(Lit) -> Option<T>,
) -> Result<Option<T>, syn::Error> {
    let literal = meta.value()?.parse::<Lit>()?;
    let span = literal.span();
    match literal {
        Lit::Bool(value) if !value.value => Ok(None),
        Lit::Bool(value) => Err(syn::Error::new(
            value.span,
            format!(
                "{key} must be {} or `false`; omit the key to derive the spelling",
                kind.describe()
            ),
        )),
        other => extract(other).map(Some).ok_or_else(|| {
            syn::Error::new(
                span,
                format!(
                    "{key} must be {} or `false`; `false` disables the spelling and omitting the \
key derives it",
                    kind.describe()
                ),
            )
        }),
    }
}

/// Parses a `crate = "..."` attribute into a [`syn::Path`].
///
/// Combines string literal extraction with path parsing so that every
/// call site that accepts a crate-path override shares one implementation.
pub(crate) fn lit_crate_path(meta: &syn::meta::ParseNestedMeta) -> Result<syn::Path, syn::Error> {
    let s = lit_str(meta, "crate")?;
    syn::parse_str(&s.value()).map_err(|e| syn::Error::new(s.span(), e))
}

/// Test-only wrapper for [`lit_str`] to enable doctests and unit tests.
///
/// This function exposes the private `lit_str` helper for doctests without
/// leaking internals into the public API in normal builds. Examples can
/// type-check while the underlying function remains private outside of
/// tests/doctests.
#[cfg(any(test, doctest))]
#[doc(hidden)]
pub fn __doc_lit_str(meta: &syn::meta::ParseNestedMeta, key: &str) -> Result<LitStr, syn::Error> {
    lit_str(meta, key)
}
