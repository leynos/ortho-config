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
    match meta {
        Meta::Path(path) => is_inert_attribute(path),
        Meta::NameValue(value) => is_inert_attribute(&value.path),
        Meta::List(list) => list_is_inert(list, may_bind),
    }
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
    //! Pins which attributes a transcription may apply.

    use super::attributes_are_inert;

    #[test]
    fn builtin_attribute_is_accepted() {
        assert!(
            attributes_are_inert("# [allow (dead_code)] struct Marker ;", &|_: &str| false,),
            "the compiler's own lint attribute expands no items",
        );
    }

    #[test]
    fn unknown_attribute_is_refused() {
        assert!(
            !attributes_are_inert(
                "# [inventory_macros :: inject] struct Marker ;",
                &|_: &str| false,
            ),
            "an attribute macro can replace the item it annotates",
        );
    }

    #[test]
    fn builtin_derive_is_accepted() {
        assert!(
            attributes_are_inert("# [derive (Debug)] struct Marker ;", &|_: &str| false),
            "a built-in derive appends only its own implementation",
        );
    }

    #[test]
    fn rebound_builtin_derive_is_refused() {
        assert!(
            !attributes_are_inert("# [derive (Debug)] struct Marker ;", &|name: &str| name
                == "Debug",),
            "an import can rebind a built-in derive name to a procedural macro",
        );
    }

    #[test]
    fn cfg_attr_payload_is_audited() {
        assert!(
            !attributes_are_inert(
                "# [cfg_attr (all (), inventory_macros :: inject)] struct Marker ;",
                &|_: &str| false,
            ),
            "cfg_attr applies its payload attributes when the condition holds",
        );
    }
}

#[cfg(test)]
mod raw_tests {
    //! Raw-spelled attribute names must reach the same payload audit.

    use super::attributes_are_inert;

    #[test]
    fn raw_derive_spelling_is_audited() {
        assert!(
            !attributes_are_inert("# [r#derive (Inject)] struct Marker ;", &|_: &str| false,),
            "`#[r#derive]` is `#[derive]`, so its payload must still be audited",
        );
    }

    #[test]
    fn raw_cfg_attr_spelling_is_audited() {
        assert!(
            !attributes_are_inert(
                "# [r#cfg_attr (all (), inventory_macros :: inject)] struct Marker ;",
                &|_: &str| false,
            ),
            "`#[r#cfg_attr]` applies its payload attributes, so they must be audited",
        );
    }
}

#[cfg(test)]
mod binding_tests {
    //! A transcription that binds a name itself must fail closed.

    use super::bindings_are_inert;

    #[test]
    fn emitted_use_binding_is_refused() {
        assert!(
            !bindings_are_inert(
                "use inventory_macros :: Inject as Debug ; # [derive (Debug)] struct Marker ;",
            ),
            "a transcription-emitted import is invisible to the call-site binding check",
        );
    }

    #[test]
    fn emitted_extern_binding_is_refused() {
        assert!(
            !bindings_are_inert("# [macro_use] extern crate inventory_macros ;"),
            "an emitted extern crate can import macro names the audit cannot resolve",
        );
    }

    #[test]
    fn plain_transcription_keeps_passing() {
        assert!(
            bindings_are_inert("# [allow (dead_code)] struct Marker ;"),
            "a transcription with no binding must still be accepted",
        );
    }
}

#[cfg(test)]
mod module_scope_tests {
    //! A transcription that changes module scope must fail closed.

    use super::{attributes_are_inert, bindings_are_inert};

    #[test]
    fn emitted_macro_use_is_refused() {
        assert!(
            !attributes_are_inert("# [macro_use] mod helpers ;", &|_: &str| false),
            "an emitted `macro_use` imports macros the call-site facts never see",
        );
    }

    #[test]
    fn emitted_path_is_refused() {
        assert!(
            !attributes_are_inert(
                "# [path = \"inventory.inc\"] pub mod error ;",
                &|_: &str| false
            ),
            "an emitted `path` makes the compiler load a file the walk never reads",
        );
    }

    #[test]
    fn emitted_raw_path_is_refused() {
        assert!(
            !attributes_are_inert(
                "# [r#path = \"inventory.inc\"] pub mod error ;",
                &|_: &str| false
            ),
            "the raw spelling names the same attribute",
        );
    }

    #[test]
    fn emitted_module_declaration_is_refused() {
        assert!(
            !bindings_are_inert("# [macro_use] mod helpers ;"),
            "an emitted module declaration is absent from the call-site facts",
        );
    }
}
