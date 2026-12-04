//! Attribute auditing for macro transcriptions.
//!
//! A `macro_rules!` transcription is rendered tokens, not a parsed item list,
//! so the file-level attribute audit never sees an attribute the transcription
//! applies when it expands. An attribute macro can replace the item it
//! annotates and a derive macro can append items to that item's scope, so
//! either can declare the inventory from tokens the source walk otherwise
//! counts only as a decoy. This module reads the transcription's own token
//! trees and accepts an attribute only when it is one of the compiler's own,
//! against the same reviewed lists the source audit uses.

use proc_macro2::{Delimiter, Group, Punct, Spacing, TokenStream, TokenTree};
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{Attribute, Meta, MetaList, Path, Token};

use super::audit::path_names;
use super::expansion::{is_inert_attribute, is_inert_derive};
use super::tokens::identifier_name;

/// Whether every attribute applied inside a rendered transcription is inert.
///
/// The stream is re-parsed from its rendering, so the answer covers the whole
/// nested token tree; an unparsable rendering fails closed. `may_bind` reports
/// whether the call site's `use` items could have rebound a name, because a
/// built-in derive is only the compiler's derive when no import supplies a
/// procedural macro under that name.
pub(super) fn attributes_are_inert(tokens: &str, may_bind: &dyn Fn(&str) -> bool) -> bool {
    let Ok(stream) = syn::parse_str::<TokenStream>(tokens) else {
        return false;
    };
    stream_is_inert(stream, may_bind)
}

/// Whether a transcription emits no binding of its own.
///
/// A `use` or `extern crate` inside the transcription is in scope for the items
/// the macro expands to, but the item list the audit reads does not contain it,
/// so the call-site binding check cannot see it. `use inventory_macros::Inject
/// as Debug;` followed by `#[derive(Debug)]` would otherwise pass as the
/// compiler's derive while the imported procedural derive appends items. Rather
/// than model the expansion's scope, any emitted binding fails closed. A
/// transcription that declares a module is refused for the same reason: the
/// declaration, and any `macro_use` on it, would reach the call site without
/// appearing in the item list, and the module's file is one this walk may not
/// read.
pub(super) fn bindings_are_inert(tokens: &str) -> bool {
    let Ok(stream) = syn::parse_str::<TokenStream>(tokens) else {
        return false;
    };
    stream_has_no_binding(stream)
}

/// Whether one token tree, at any depth, names no `use` or `extern` item.
fn stream_has_no_binding(stream: TokenStream) -> bool {
    stream.into_iter().all(|tree| match tree {
        TokenTree::Group(group) => stream_has_no_binding(group.stream()),
        TokenTree::Ident(ident) => !matches!(ident.to_string().as_str(), "use" | "extern" | "mod"),
        TokenTree::Punct(_) | TokenTree::Literal(_) => true,
    })
}

/// Whether every attribute in one token tree, at any depth, is inert.
fn stream_is_inert(stream: TokenStream, may_bind: &dyn Fn(&str) -> bool) -> bool {
    let mut trees = stream.into_iter().peekable();
    while let Some(tree) = trees.next() {
        match tree {
            TokenTree::Group(group) => {
                if !stream_is_inert(group.stream(), may_bind) {
                    return false;
                }
            }
            TokenTree::Punct(punct) if punct.as_char() == '#' => {
                let Some(TokenTree::Group(group)) = trees.next() else {
                    return false;
                };
                if group.delimiter() != Delimiter::Bracket
                    || !attribute_is_inert(group.stream(), may_bind)
                {
                    return false;
                }
            }
            TokenTree::Punct(_) | TokenTree::Ident(_) | TokenTree::Literal(_) => {}
        }
    }
    true
}

/// Whether one `#[...]` group names a compiler attribute.
fn attribute_is_inert(inner: TokenStream, may_bind: &dyn Fn(&str) -> bool) -> bool {
    let outer = [
        TokenTree::Punct(Punct::new('#', Spacing::Alone)),
        TokenTree::Group(Group::new(Delimiter::Bracket, inner)),
    ]
    .into_iter()
    .collect::<TokenStream>();
    let Ok(attributes) = Attribute::parse_outer.parse2(outer) else {
        return false;
    };
    !attributes.is_empty()
        && attributes
            .iter()
            .all(|attribute| meta_is_inert(&attribute.meta, may_bind))
}

/// Whether one attribute's meta names no item-producing expansion.
fn meta_is_inert(meta: &Meta, may_bind: &dyn Fn(&str) -> bool) -> bool {
    if expands_module_scope(meta.path()) {
        return false;
    }
    if is_rebound_prelude(meta, may_bind) {
        return false;
    }
    match meta {
        Meta::Path(path) => is_inert_attribute(path),
        Meta::NameValue(value) => is_inert_attribute(&value.path),
        Meta::List(list) => list_is_inert(list, may_bind),
    }
}

/// Whether an import rebinds a prelude attribute macro this meta names.
///
/// `test` and `derive` are prelude macros, so an import that rebinds either
/// makes the attribute an imported macro the audit cannot read.
fn is_rebound_prelude(meta: &Meta, may_bind: &dyn Fn(&str) -> bool) -> bool {
    sole_ident(meta.path())
        .is_some_and(|name| matches!(name.as_str(), "test" | "derive") && may_bind(&name))
}

/// The single identifier one path spells, with a raw prefix removed.
fn sole_ident(path: &Path) -> Option<String> {
    path.get_ident().map(identifier_name)
}

/// Whether one attribute changes which items a module contains.
///
/// `#[macro_use]` imports a module's `macro_rules!` definitions into the
/// enclosing scope, and `#[path]` makes the compiler load a file this walk
/// never reads. Both are inert on parsed source because the walk sees the
/// module and its file; inside a transcription it sees neither, so the module
/// the expansion declares would be counted from whatever sits beside it.
fn expands_module_scope(path: &Path) -> bool {
    path_names(path, "macro_use") || path_names(path, "path")
}

/// Whether one parenthesised attribute's arguments keep it inert.
fn list_is_inert(list: &MetaList, may_bind: &dyn Fn(&str) -> bool) -> bool {
    if path_names(&list.path, "derive") {
        return derives_are_inert(list, may_bind);
    }
    if path_names(&list.path, "cfg_attr") {
        return applied_attributes_are_inert(list, may_bind);
    }
    is_inert_attribute(&list.path)
}

/// Whether every derive names one of the compiler's own and no import rebinds it.
fn derives_are_inert(list: &MetaList, may_bind: &dyn Fn(&str) -> bool) -> bool {
    let Ok(derives) = list.parse_args_with(Punctuated::<Path, Token![,]>::parse_terminated) else {
        return false;
    };
    derives.iter().all(|derive| {
        is_inert_derive(derive)
            && derive
                .get_ident()
                .is_none_or(|ident| !may_bind(&identifier_name(ident)))
    })
}

/// Whether every attribute `cfg_attr` applies is inert.
///
/// The first argument is the condition, which expands nothing; the rest are
/// applied when it holds, and `cfg_attr` nests, so each is audited in turn.
fn applied_attributes_are_inert(list: &MetaList, may_bind: &dyn Fn(&str) -> bool) -> bool {
    let Ok(arguments) = list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
    else {
        return false;
    };
    arguments.len() >= 2
        && arguments
            .iter()
            .skip(1)
            .all(|applied| meta_is_inert(applied, may_bind))
}
#[cfg(test)]
mod tests {
    //! Pins which attributes and bindings a transcription may emit.

    use super::{attributes_are_inert, bindings_are_inert};
    use rstest::rstest;

    /// The verdicts for every shape a transcription attribute may take.
    #[rstest]
    // The compiler's own lint attribute expands no items.
    #[case::builtin_attribute("# [allow (dead_code)] struct Marker ;", None, true)]
    // An attribute macro can replace the item it annotates.
    #[case::unknown_attribute("# [inventory_macros :: inject] struct Marker ;", None, false)]
    // A built-in derive appends only its own implementation.
    #[case::builtin_derive("# [derive (Debug)] struct Marker ;", None, true)]
    // An import can rebind a built-in derive name to a procedural macro.
    #[case::rebound_builtin_derive("# [derive (Debug)] struct Marker ;", Some("Debug"), false)]
    // `cfg_attr` applies its payload attributes when the condition holds.
    #[case::cfg_attr_payload(
        "# [cfg_attr (all (), inventory_macros :: inject)] struct Marker ;",
        None,
        false
    )]
    // `#[r#derive]` is `#[derive]`, so its payload must still be audited.
    #[case::raw_derive("# [r#derive (Inject)] struct Marker ;", None, false)]
    // `#[r#cfg_attr]` applies its payload attributes, so they must be audited.
    #[case::raw_cfg_attr(
        "# [r#cfg_attr (all (), inventory_macros :: inject)] struct Marker ;",
        None,
        false
    )]
    // An emitted `macro_use` imports macros the call-site facts never see.
    #[case::emitted_macro_use("# [macro_use] mod helpers ;", None, false)]
    // An emitted `path` makes the compiler load a file the walk never reads.
    #[case::emitted_path("# [path = \"inventory.inc\"] pub mod error ;", None, false)]
    // The raw spelling names the same attribute.
    #[case::emitted_raw_path("# [r#path = \"inventory.inc\"] pub mod error ;", None, false)]
    // A nested `cfg_attr` applies `macro_use`, so the payload is audited.
    #[case::nested_cfg_attr_macro_use(
        "# [cfg_attr (all (), cfg_attr (all (), macro_use))] mod helpers ;",
        None,
        false
    )]
    // An imported `test` macro rebinds the prelude attribute of that name.
    #[case::rebound_test("# [test] fn probe () {}", Some("test"), false)]
    // The same rebinding applies to `derive`.
    #[case::rebound_derive("# [derive (Debug)] struct Marker ;", Some("derive"), false)]
    // A nested `cfg_attr` applies `path` too.
    #[case::nested_cfg_attr_path(
        "# [cfg_attr (all (), path = \"inventory.inc\")] pub mod error ;",
        None,
        false
    )]
    fn attribute_verdicts(
        #[case] tokens: &str,
        #[case] rebound: Option<&str>,
        #[case] expected: bool,
    ) {
        let may_bind = |name: &str| rebound == Some(name);
        assert_eq!(
            attributes_are_inert(tokens, &may_bind),
            expected,
            "unexpected verdict for `{tokens}` with rebound {rebound:?}",
        );
    }

    /// The verdicts for bindings and module declarations a transcription emits.
    #[rstest]
    // A transcription-emitted import is invisible to the call-site binding check.
    #[case::emitted_use(
        "use inventory_macros :: Inject as Debug ; # [derive (Debug)] struct Marker ;",
        false
    )]
    // An emitted extern crate can import macro names the audit cannot resolve.
    #[case::emitted_extern("# [macro_use] extern crate inventory_macros ;", false)]
    // A transcription with no binding must still be accepted.
    #[case::plain_transcription("# [allow (dead_code)] struct Marker ;", true)]
    // An emitted module declaration is absent from the call-site facts.
    #[case::emitted_module("# [macro_use] mod helpers ;", false)]
    fn binding_verdicts(#[case] tokens: &str, #[case] expected: bool) {
        assert_eq!(
            bindings_are_inert(tokens),
            expected,
            "unexpected binding verdict for `{tokens}`",
        );
    }
}
