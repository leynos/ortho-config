//! How a rendered `use` tree is classified as a local or foreign glob.
//!
//! A glob that reaches only a sibling module this walk reads is the reviewed
//! `anstyle` shape; an absolute glob, or one revisiting a name the crate does
//! not declare, reaches a crate whose source the walk never reads and fails
//! closed. The `use` reader here also resolves a grouped `self` leaf to its
//! parent type, which is the name the declaration actually binds.

use syn::Item;

use super::audit::is_error_kind_name;
use super::tokens::identifier_name;

/// Whether one `use` tree is a glob this walk cannot resolve.
pub(super) fn unproven_glob(tree: &syn::UseTree, is_absolute: bool, items: &[Item]) -> bool {
    if !contains_glob(tree) {
        return false;
    }
    // A leading `::` reaches the extern prelude, so a same-named module in this
    // item list says nothing about where the glob resolves.
    if is_absolute {
        return true;
    }
    match tree {
        syn::UseTree::Glob(_) | syn::UseTree::Group(_) => true,
        syn::UseTree::Rename(_) | syn::UseTree::Name(_) => false,
        syn::UseTree::Path(path) => {
            let root = identifier_name(&path.ident);
            // `self` and `super` reach only the enclosing modules this walk
            // reads — but only at one segment. `self::alias::*` resolves
            // `alias` in this module, where it can be a `use` alias for
            // another crate, exactly as a multi-segment `crate::` path can.
            if matches!(root.as_str(), "self" | "super" | "crate") {
                return !matches!(&*path.tree, syn::UseTree::Glob(_));
            }
            // A sibling-module glob carries only names read from that module's
            // own source, which is the reviewed `anstyle` shape.
            let is_sibling = matches!(&*path.tree, syn::UseTree::Glob(_));
            !(is_sibling && declares_module(items, &root))
        }
    }
}

/// Whether one `use` tree contains a glob anywhere.
fn contains_glob(tree: &syn::UseTree) -> bool {
    match tree {
        syn::UseTree::Glob(_) => true,
        syn::UseTree::Path(path) => contains_glob(&path.tree),
        syn::UseTree::Group(group) => group.items.iter().any(contains_glob),
        syn::UseTree::Name(_) | syn::UseTree::Rename(_) => false,
    }
}

/// Whether one item list declares a module with this name.
fn declares_module(items: &[Item], name: &str) -> bool {
    items
        .iter()
        .any(|item| matches!(item, Item::Mod(module) if identifier_name(&module.ident) == name))
}

/// Whether one `use` tree names `ErrorKind` at any leaf.
pub(super) fn written_use_binds_error_kind(
    tree: &syn::UseTree,
    parent: Option<&syn::Ident>,
) -> bool {
    match tree {
        // `use foreign::ErrorKind::{self};` binds the parent type under the
        // name the declaration spells, so a `self` leaf names its parent.
        syn::UseTree::Name(name) if identifier_name(&name.ident) == "self" => {
            parent.is_some_and(is_error_kind_name)
        }
        syn::UseTree::Name(name) => is_error_kind_name(&name.ident),
        syn::UseTree::Rename(rename) => {
            is_error_kind_name(&rename.ident) || is_error_kind_name(&rename.rename)
        }
        syn::UseTree::Path(path) => written_use_binds_error_kind(&path.tree, Some(&path.ident)),
        syn::UseTree::Group(group) => group
            .items
            .iter()
            .any(|item| written_use_binds_error_kind(item, parent)),
        syn::UseTree::Glob(_) => false,
    }
}

#[cfg(test)]
mod tests {
    //! Pins the glob classification and grouped-`self` binding rules.

    use syn::parse_file;

    fn glob_verdicts(source: &str) -> Vec<bool> {
        let file = parse_file(source).expect("test source should parse");
        file.items
            .iter()
            .filter_map(|item| match item {
                syn::Item::Use(declaration) => Some(super::unproven_glob(
                    &declaration.tree,
                    declaration.leading_colon.is_some(),
                    &file.items,
                )),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn an_absolute_glob_is_unproven() {
        let verdicts = glob_verdicts("mod foreign {} pub use ::foreign::*;");
        assert_eq!(
            verdicts,
            vec![true],
            "a leading `::` reaches the extern prelude and must fail closed, found {verdicts:?}",
        );
    }

    #[test]
    fn a_sibling_module_glob_stays_accepted() {
        let verdicts = glob_verdicts("mod sibling {} pub use sibling::*;");
        assert_eq!(
            verdicts,
            vec![false],
            "a sibling-module glob is the reviewed shape, found {verdicts:?}",
        );
    }

    #[test]
    fn a_grouped_self_import_binds_its_parent_type() {
        let file = parse_file("pub use foreign::ErrorKind::{self};").expect("source should parse");
        let binds: Vec<bool> = file
            .items
            .iter()
            .filter_map(|item| match item {
                syn::Item::Use(declaration) => {
                    Some(super::written_use_binds_error_kind(&declaration.tree, None))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            binds,
            vec![true],
            "a grouped `self` leaf binds the parent type, found {binds:?}",
        );
    }
}
