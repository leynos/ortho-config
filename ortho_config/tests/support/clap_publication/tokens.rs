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

/// One rendered token stream or fragment, as `proc-macro2` prints it.
///
/// The audit reads `syn`'s rendering rather than parsing every fragment again,
/// so the text carries a contract of its own: tokens are separated by spaces,
/// and the identifier immediately before a `!` names the invoked macro. The
/// wrapper keeps that contract in the type instead of in a bare `&str`, which
/// also keeps the readers below from accepting text that was never rendered.
#[derive(Clone, Copy)]
pub(super) struct Rendered<'a>(&'a str);

impl<'a> Rendered<'a> {
    /// Wraps text a caller has already rendered from a token stream.
    pub(super) const fn of(text: &'a str) -> Self {
        Self(text)
    }

    /// Whether the tokens can spell the inventory's identifier.
    pub(super) fn mentions_inventory(self) -> bool {
        self.0
            .split(|character: char| !(character.is_alphanumeric() || character == '_'))
            .any(|token| token == INVENTORY)
    }

    /// The macros a rendered transcription invokes.
    ///
    /// A call is a name followed by `!` and a delimiter group, so `!=` and
    /// prefix negation are not mistaken for invocations. A qualified call
    /// keeps its full path, with the rendering's spaces removed:
    /// `crate::provider::assert!` is not the prelude macro of its last
    /// segment, so the path resolves to no scope entry or inert name and the
    /// audit fails closed. A word the audit cannot read becomes a
    /// `::`-prefixed marker for the same reason.
    pub(super) fn invoked_macro_names(self) -> Vec<String> {
        let mut names = Vec::new();
        let mut rest = self.0;
        while let Some((before, after)) = rest.split_once('!') {
            if Self::of(after).starts_delimiter() {
                names.push(Self::of(before).invoked_name());
            }
            rest = after;
        }
        names
    }

    /// Whether the tokens after `!` open a macro invocation's delimiter group.
    fn starts_delimiter(self) -> bool {
        matches!(self.0.trim_start().chars().next(), Some('(' | '[' | '{'))
    }

    /// The name or path the tokens before `!` spell.
    ///
    /// `syn` renders a path with spaces around `::`, so a qualified call
    /// reaches here as `crate :: provider :: assert`. Only identifiers joined
    /// by `::` form one path; two adjacent identifiers are separate tokens and
    /// only the last names the invoked macro. The path is returned with its
    /// whitespace removed so it cannot match a bare name in the macro scope or
    /// the inert list. A word that is not an identifier becomes a `::<word>`
    /// marker for the same reason: it must resolve to nothing.
    fn invoked_name(self) -> String {
        let words: Vec<Self> = self.0.split_whitespace().map(Self::of).collect();
        let Some((last, before_last)) = words.split_last() else {
            return "::".to_owned();
        };
        let mut path: Vec<Self> = vec![*last];
        let mut remaining = before_last;
        while let Some((separator, before_separator)) = remaining.split_last() {
            if separator.0 != "::" {
                break;
            }
            let Some((segment, before_segment)) = before_separator.split_last() else {
                break;
            };
            if !segment.is_path_segment() {
                break;
            }
            path.push(*separator);
            path.push(*segment);
            remaining = before_segment;
        }
        path.reverse();
        let joined = path.iter().map(|word| word.0).collect::<String>();
        if joined.contains("::") {
            return joined;
        }
        // `joined` is a local, so it gets its own rendering lifetime rather
        // than borrowing through the receiver's.
        if let Some(name) = Rendered(joined.as_str()).macro_name() {
            return name.to_owned();
        }
        format!("::{joined}")
    }

    /// Whether this word is one `::`-joined run of identifiers.
    fn is_path_segment(self) -> bool {
        self.0
            .split("::")
            .all(|segment| !segment.is_empty() && Self::of(segment).is_identifier())
    }

    /// The macro name this word spells, with a raw identifier normalized.
    ///
    /// Rust treats `r#include` and `include` as one identifier, so dropping the
    /// prefix is what makes the name resolve the way the compiler resolves it.
    /// Leaving the raw spelling unrecognized would instead treat the invocation
    /// as naming no macro at all, which is how a wrapper can hide its splice.
    fn macro_name(self) -> Option<&'a str> {
        let plain = self.strip_raw_prefix();
        Self::of(plain).is_identifier().then_some(plain)
    }

    /// Whether this token is one Rust identifier.
    ///
    /// The compiler's identifier grammar is not `char::is_alphanumeric`: a
    /// combining mark is a valid continuation character, so `q̇` names a
    /// macro. Letting `syn` decide follows the grammar the compiler uses, and
    /// a name this check cannot read is refused by [`Self::invoked_name`]
    /// rather than dropped from the invocation list.
    fn is_identifier(self) -> bool {
        syn::Ident::parse_any.parse_str(self.0).is_ok()
    }

    /// This rendering with a raw-identifier prefix removed.
    fn strip_raw_prefix(self) -> &'a str {
        self.0.strip_prefix("r#").unwrap_or(self.0)
    }
}

/// The name an identifier denotes, with a raw identifier normalized.
///
/// Rust treats `r#compile_error` and `compile_error` as one identifier, so a
/// definition, a call, a `use` binding, a type name, and a module name all have
/// to be recorded the same way. Comparing rendered spellings instead lets a
/// definition under the raw prefix resolve no call, which is how a splice hides
/// behind a name the audit trusts.
pub(super) fn identifier_name(ident: &syn::Ident) -> String {
    Rendered::of(&ident.to_string())
        .strip_raw_prefix()
        .to_owned()
}

/// Render a macro path the way the source spells it.
pub(super) fn quote_path(path: &Path) -> String {
    path.segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect::<Vec<_>>()
        .join("::")
}

#[cfg(test)]
mod tests {
    //! Pins the token-reader rules the macro audit relies on.

    use super::Rendered;

    #[test]
    fn qualification_is_kept_so_it_resolves_to_nothing() {
        let names = Rendered::of("crate :: helper :: compile_error ! ()").invoked_macro_names();
        assert_eq!(
            names,
            vec!["crate::helper::compile_error".to_owned()],
            "a qualified call must keep its path rather than reduce to its last segment, found {names:?}",
        );
    }

    #[test]
    fn ordinary_calls_keep_their_name() {
        let names = Rendered::of("compile_error ! (\"boom\")").invoked_macro_names();
        assert_eq!(
            names,
            vec!["compile_error".to_owned()],
            "an unqualified call should keep its name, found {names:?}",
        );
    }

    #[test]
    fn preceding_tokens_are_not_part_of_the_path() {
        let names =
            Rendered::of("prefix ; crate :: helper :: compile_error ! ()").invoked_macro_names();
        assert_eq!(
            names,
            vec!["crate::helper::compile_error".to_owned()],
            "only the contiguous path before `!` belongs to the name, found {names:?}",
        );
    }

    #[test]
    fn a_preceding_keyword_is_not_part_of_the_name() {
        let names = Rendered::of("return helper ! ()").invoked_macro_names();
        assert_eq!(
            names,
            vec!["helper".to_owned()],
            "adjacent identifiers without `::` are separate tokens, found {names:?}",
        );
    }

    #[test]
    fn comparison_is_not_an_invocation() {
        let names = Rendered::of("left != right").invoked_macro_names();
        assert!(
            names.is_empty(),
            "`!=` must not read as a macro call, found {names:?}",
        );
    }

    #[test]
    fn combining_mark_is_an_identifier() {
        assert!(
            Rendered::of("q\u{307}").is_identifier(),
            "a combining mark is a valid identifier continuation character",
        );
    }
}
