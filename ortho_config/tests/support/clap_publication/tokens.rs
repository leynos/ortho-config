//! Rendered-token readers for the item-macro audit.
//!
//! `syn` renders a macro body or call as a token stream, and the audit reads
//! that rendering without parsing it again: whether the tokens can spell the
//! inventory's identifier, which macros they invoke, and how a path reads in a
//! diagnostic. Rendering separates tokens with spaces, which is what makes the
//! identifier immediately before a `!` the invoked macro's name.
//!
//! A name can carry `r#`: `proc-macro2` prints a raw identifier with its
//! prefix, and Rust resolves `r#include` to the same macro as `include`,
//! `r#ErrorKind` to the same type as `ErrorKind`, and `#[r#cfg]` to the same
//! attribute as `#[cfg]`. The prefix is removed before a name is resolved or
//! compared, so a declaration cannot hide behind a spelling the audit declines
//! to recognize. [`identifier_name`] is the one place that rule lives, because a
//! spelling normalized in one module and compared raw in another is exactly the
//! gap the fixtures beside it exist to catch.

use syn::Path;
use syn::ext::IdentExt;
use syn::parse::Parser;

/// The identifier a generated inventory would have to spell.
const INVENTORY: &str = "ErrorKind";

/// Whether the tokens can spell the inventory's identifier.
pub(super) fn mentions_inventory(tokens: &str) -> bool {
    tokens
        .split(|character: char| !(character.is_alphanumeric() || character == '_'))
        .any(|token| token == INVENTORY)
}

/// The macros a rendered transcription invokes.
///
/// A call is a name followed by `!` and a delimiter group, so `!=` and prefix
/// negation are not mistaken for invocations. A qualified call keeps its full
/// path, with the rendering's spaces removed: `crate::provider::assert!` is
/// not the prelude macro of its last segment, so the path resolves to no scope
/// entry or inert name and the audit fails closed. A word the audit cannot
/// read becomes a `::`-prefixed marker for the same reason.
pub(super) fn invoked_macro_names(tokens: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = tokens;
    while let Some((before, after)) = rest.split_once('!') {
        if starts_delimiter(after) {
            names.push(invoked_name(before));
        }
        rest = after;
    }
    names
}

/// Whether the tokens after `!` open a macro invocation's delimiter group.
fn starts_delimiter(after: &str) -> bool {
    matches!(after.trim_start().chars().next(), Some('(' | '[' | '{'))
}

/// The name or path the tokens before `!` spell.
///
/// `syn` renders a path with spaces around `::`, so a qualified call reaches
/// here as `crate :: provider :: assert`. Qualification is detected from
/// either rendering, and the path is returned with its whitespace removed so
/// it cannot match a bare name in the macro scope or the inert list. A word
/// that is not an identifier becomes a `::<word>` marker for the same reason:
/// it must resolve to nothing.
fn invoked_name(before: &str) -> String {
    let words: Vec<&str> = before.split_whitespace().collect();
    let mut path: Vec<&str> = Vec::new();
    for word in words.iter().rev() {
        if *word != "::" && !is_path_segment(word) {
            break;
        }
        path.push(word);
    }
    path.reverse();
    let joined = path.concat();
    if joined.contains("::") {
        return joined;
    }
    macro_name(&joined).map_or_else(|| format!("::{joined}"), str::to_owned)
}

/// Whether a rendered word is one `::`-joined run of identifiers.
fn is_path_segment(word: &str) -> bool {
    word.split("::")
        .all(|segment| !segment.is_empty() && is_identifier(segment))
}

/// The name an identifier denotes, with a raw identifier normalized.
///
/// Rust treats `r#compile_error` and `compile_error` as one identifier, so a
/// definition, a call, a `use` binding, a type name, and a module name all have
/// to be recorded the same way. Comparing rendered spellings instead lets a
/// definition under the raw prefix resolve no call, which is how a splice hides
/// behind a name the audit trusts.
pub(super) fn identifier_name(ident: &syn::Ident) -> String {
    strip_raw_prefix(&ident.to_string()).to_owned()
}

/// The same normalization for a name already rendered as text.
fn strip_raw_prefix(rendered: &str) -> &str {
    rendered.strip_prefix("r#").unwrap_or(rendered)
}

/// The macro name a rendered word spells, with a raw identifier normalized.
///
/// Rust treats `r#include` and `include` as one identifier, so dropping the
/// prefix is what makes the name resolve the way the compiler resolves it.
/// Leaving the raw spelling unrecognized would instead treat the invocation as
/// naming no macro at all, which is how a wrapper can hide its splice.
fn macro_name(word: &str) -> Option<&str> {
    let plain = strip_raw_prefix(word);
    is_identifier(plain).then_some(plain)
}

/// Whether a rendered token is one Rust identifier.
///
/// The compiler's identifier grammar is not `char::is_alphanumeric`: a
/// combining mark is a valid continuation character, so `q̇` names a macro.
/// Letting `syn` decide follows the grammar the compiler uses, and a name this
/// check cannot read is refused by [`invoked_name`] rather than dropped from
/// the invocation list.
fn is_identifier(word: &str) -> bool {
    syn::Ident::parse_any.parse_str(word).is_ok()
}

/// Render a macro path the way the source spells it.
pub(super) fn quote_path(path: &Path) -> String {
    path.segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect::<Vec<_>>()
        .join("::")
}

/// Join one inline module name onto the path of its enclosing modules.
///
/// The refusal diagnostics name where a bad shape was found, so both the
/// nested-enum walk and the export-binding walk build the same dotted path.
pub(super) fn module_path(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}::{name}")
    }
}

#[cfg(test)]
mod tests {
    //! Pins the token-reader rules the macro audit relies on.

    use super::{invoked_macro_names, is_identifier};

    #[test]
    fn qualification_is_kept_so_it_resolves_to_nothing() {
        let names = invoked_macro_names("crate :: helper :: compile_error ! ()");
        assert_eq!(
            names,
            vec!["crate::helper::compile_error".to_owned()],
            "a qualified call must keep its path rather than reduce to its last segment, found {names:?}",
        );
    }

    #[test]
    fn ordinary_calls_keep_their_name() {
        let names = invoked_macro_names("compile_error ! (\"boom\")");
        assert_eq!(
            names,
            vec!["compile_error".to_owned()],
            "an unqualified call should keep its name, found {names:?}",
        );
    }

    #[test]
    fn preceding_tokens_are_not_part_of_the_path() {
        let names = invoked_macro_names("prefix ; crate :: helper :: compile_error ! ()");
        assert_eq!(
            names,
            vec!["crate::helper::compile_error".to_owned()],
            "only the contiguous path before `!` belongs to the name, found {names:?}",
        );
    }

    #[test]
    fn comparison_is_not_an_invocation() {
        let names = invoked_macro_names("left != right");
        assert!(
            names.is_empty(),
            "`!=` must not read as a macro call, found {names:?}",
        );
    }

    #[test]
    fn combining_mark_is_an_identifier() {
        assert!(
            is_identifier("q\u{307}"),
            "a combining mark is a valid identifier continuation character",
        );
    }
}
