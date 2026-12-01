//! Audit that a reviewed glob's crate cannot supply an inventory.
//!
//! The classifier trusts a glob rooted at a reviewed crate because that crate's
//! `*` cannot supply an inventory the walk never counts. Taking the spelling on
//! trust is what earlier review rounds kept finding holes in, so the property
//! is checked instead: the crate is resolved from the same graph and refused if
//! it declares the inventory name at any depth, including inside an inline
//! module or a re-export chain. Globs and macros are reported as unproven
//! unless their shape provably carries only names this walk already reads.

use anyhow::{Context, Result, bail};
use camino::{Utf8Path, Utf8PathBuf};
use cap_std::ambient_authority;
use cap_std::fs_utf8::Dir;
use cargo_metadata::Package;
use syn::Item;

use super::audit::{declares_module_path, is_error_kind_name};
use super::expansion::refuse_unverified_attributes;
use super::imports::CrateScope;
use super::library::library_crate_root;
use super::source::{parse_sources, rust_sources};
use super::tokens::identifier_name;

/// Build the crate scope from the parsed crate root, which must be present.
///
/// `cargo metadata` reports the crate root as an absolute path while `parsed`
/// is keyed by paths relative to the source root, so the two are compared
/// through the strip. A root that is not among the parsed sources is a walk
/// this audit cannot bound, and it fails closed rather than leaving the scope
/// empty and trusting a crate-root alias.
fn crate_root_scope(
    parsed: &[(Utf8PathBuf, syn::File)],
    crate_root: &Utf8Path,
    source_root: &Utf8Path,
    package: &str,
) -> Result<CrateScope> {
    let relative_root = crate_root.strip_prefix(source_root).with_context(|| {
        format!("the crate root {crate_root} of {package} should sit below {source_root}")
    })?;
    let Some((_, root)) = parsed
        .iter()
        .find(|(relative, _)| relative.as_path() == relative_root)
    else {
        bail!(
            "the crate root {relative_root} of {package} was not among the parsed sources, so the \
             crate-root aliases this audit must respect are unknown and it fails closed",
        );
    };
    let mut scope = CrateScope::default();
    scope.set_root_modules(root);
    Ok(scope)
}

/// Whether a reviewed glob's crate declares the inventory name at all.
///
/// The gate trusts a glob rooted at a reviewed crate because that crate's `*`
/// cannot supply an inventory the walk never counts. Taking the spelling on
/// trust is what earlier review rounds kept finding holes in, so the property
/// is checked instead: the crate is resolved from the same graph and refused if
/// it declares the inventory name at any depth, including inside an inline
/// module or a re-export chain. Globs and macros are reported as unproven
/// unless their shape provably carries only names this walk already reads.
pub(crate) fn reviewed_glob_supplies_no_inventory(package: &Package) -> Result<()> {
    let crate_root = library_crate_root(package)?;
    let Some(source_root) = crate_root.parent() else {
        bail!("{crate_root} should sit in a source directory");
    };
    let directory = Dir::open_ambient_dir(source_root, ambient_authority())
        .with_context(|| format!("open {source_root} to audit {} exports", package.name))?;
    let sources = rust_sources(&directory, Utf8Path::new(""))?;
    let parsed = parse_sources(&directory, source_root, &sources)?;
    audit_glob_sources(&package.name, &parsed, &crate_root, source_root)
}

/// Audit every parsed source of a reviewed glob's crate.
///
/// The whole crate is audited, not only the files a glob can reach: an
/// attribute macro on any item can replace it, and the crate-root aliases that
/// decide a derive import's meaning are read from the crate root, so the scope
/// is built once from the parsed root and every file is checked against it.
fn audit_glob_sources(
    package: &str,
    parsed: &[(Utf8PathBuf, syn::File)],
    crate_root: &Utf8Path,
    source_root: &Utf8Path,
) -> Result<()> {
    let root_scope = crate_root_scope(parsed, crate_root, source_root, package)?;
    for (relative, file) in parsed {
        // A procedural attribute or derive can add an `ErrorKind` the parse
        // does not show, so the shared attribute audit runs over every file
        // before its items are trusted, exactly as the counted source's is.
        refuse_unverified_attributes(file, &root_scope, relative)?;
        if let Some(place) = mentions_error_kind(&file.items, "") {
            bail!(
                "the reviewed glob crate {package} declares `ErrorKind` in {relative} {place}, so \
                 its glob can supply an inventory the count never certifies",
            );
        }
    }
    Ok(())
}

/// Where a file's declarations mention `ErrorKind`, if they do.
///
/// A re-exported inventory can sit in an inline module and reach the crate root
/// through a glob, so the walk descends inline modules and treats an unproven
/// glob or item-producing macro as a hazard rather than assuming it harmless.
fn mentions_error_kind(items: &[Item], prefix: &str) -> Option<String> {
    // A `#[path]` redirect can load a file outside the scanned tree, so the
    // module it declares is unproven whatever that file holds.
    if let Some(place) = path_redirect(items) {
        return Some(format!("{place} a `#[path]` redirect"));
    }
    items
        .iter()
        .find_map(|item| unproven_item(item, items).map(|why| format!("{}{why}", in_place(prefix))))
        .or_else(|| {
            items.iter().find_map(|item| {
                let Item::Mod(module) = item else {
                    return None;
                };
                let (_, nested) = module.content.as_ref()?;
                let path = join_module(prefix, &module.ident.to_string());
                mentions_error_kind(nested, &path)
            })
        })
}

/// Why one item makes the file unproven, or `None` when it is accounted for.
fn unproven_item(item: &Item, items: &[Item]) -> Option<&'static str> {
    match item {
        Item::Enum(definition) => names_inventory(&definition.ident),
        Item::Struct(item_struct) => names_inventory(&item_struct.ident),
        Item::Union(union) => names_inventory(&union.ident),
        Item::Type(alias) => names_inventory(&alias.ident),
        Item::Trait(trait_item) => names_inventory(&trait_item.ident),
        Item::Use(declaration) if written_use_binds_error_kind(&declaration.tree) => Some(""),
        Item::Use(declaration) if unproven_glob(&declaration.tree, items) => {
            Some(" a glob re-export")
        }
        Item::Macro(invocation) if macro_may_produce_inventory(invocation, items) => {
            Some(" an item-producing macro")
        }
        _ => None,
    }
}

/// The diagnostic suffix for an item declared under the inventory name.
fn names_inventory(ident: &syn::Ident) -> Option<&'static str> {
    if is_error_kind_name(ident) {
        Some("")
    } else {
        None
    }
}

/// Whether an item macro's transcription could declare the inventory.
///
/// A `macro_rules!` body can only produce what its own tokens spell, so the
/// transcription is read for the name; `include!` splices a file the walk never
/// opens, so it is unproven whatever its argument.
fn macro_may_produce_inventory(invocation: &syn::ItemMacro, items: &[Item]) -> bool {
    // A `macro_rules!` definition declares nothing at item level; only a call
    // to it can.
    if invocation.mac.path.is_ident("macro_rules") {
        return false;
    }
    // `include!` splices a file this walk never opens, so it is unproven
    // whatever its argument. Any other item macro is unproven unless a
    // `macro_rules!` of the same name is declared here and its whole
    // transcription — including a wrapper that re-emits another macro — spells
    // no `ErrorKind` and calls nothing this walk cannot read.
    if invocation.mac.path.is_ident("include")
        || invocation.mac.tokens.to_string().contains("ErrorKind")
    {
        return true;
    }
    local_transcription(items, &invocation.mac.path)
        .is_none_or(|tokens| transcription_is_unproven(&tokens))
}

/// The tokens of a local `macro_rules!` definition with this name, if any.
fn local_transcription(items: &[Item], path: &syn::Path) -> Option<String> {
    let name = path.get_ident()?;
    items.iter().find_map(|item| {
        let Item::Macro(definition) = item else {
            return None;
        };
        if !definition.mac.path.is_ident("macro_rules") {
            return None;
        }
        let tokens = definition.mac.tokens.to_string();
        tokens.starts_with(&name.to_string()).then_some(tokens)
    })
}

/// Whether a local transcription's tokens can reach an unproven shape.
fn transcription_is_unproven(tokens: &str) -> bool {
    tokens.contains("ErrorKind") || tokens.contains("include") || tokens.contains("!(")
}

/// Join one inline module name onto the path of its enclosing modules.
fn join_module(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}::{name}")
    }
}

/// Name the place a declaration was found for the diagnostic.
fn in_place(prefix: &str) -> String {
    if prefix.is_empty() {
        "at the file level".to_owned()
    } else {
        format!("inside `mod {prefix}`")
    }
}

/// Whether one glob re-export can carry a name this walk never reads.
///
/// A glob of a sibling module declared in the same item list cannot: the walk
/// reads that module's own source next. Anything else — a deeper path, an
/// external crate, or a glob inside a group — is unproven.
fn unproven_glob(tree: &syn::UseTree, items: &[Item]) -> bool {
    if !contains_glob(tree) {
        return false;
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

/// Where one item list redirects a module through `#[path]`, if it does.
fn path_redirect(items: &[Item]) -> Option<String> {
    items.iter().find_map(|item| {
        let Item::Mod(module) = item else {
            return None;
        };
        // The shared recursive search resolves `cfg_attr`, so a redirect
        // applied through it is caught as well as a directly written one.
        declares_module_path(&module.attrs).then(|| format!("at `mod {}`", module.ident))
    })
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
fn written_use_binds_error_kind(tree: &syn::UseTree) -> bool {
    match tree {
        syn::UseTree::Name(name) => is_error_kind_name(&name.ident),
        syn::UseTree::Rename(rename) => {
            is_error_kind_name(&rename.ident) || is_error_kind_name(&rename.rename)
        }
        syn::UseTree::Path(path) => written_use_binds_error_kind(&path.tree),
        syn::UseTree::Group(group) => group.items.iter().any(written_use_binds_error_kind),
        syn::UseTree::Glob(_) => false,
    }
}

#[cfg(test)]
mod tests {
    //! Pins the crate-root scope the reviewed-glob audit builds.

    use super::{audit_glob_sources, crate_root_scope};
    use camino::{Utf8Path, Utf8PathBuf};
    use syn::parse_file;

    fn parsed(files: &[(&str, &str)]) -> Vec<(Utf8PathBuf, syn::File)> {
        files
            .iter()
            .map(|(relative, source)| {
                let file = parse_file(source).expect("test source should parse");
                (Utf8PathBuf::from(*relative), file)
            })
            .collect()
    }

    #[test]
    fn crate_root_alias_is_found_through_the_relative_path() {
        let files = parsed(&[
            (
                "lib.rs",
                "extern crate inventory_macros as alloc; mod error;",
            ),
            ("error.rs", "use alloc::Inject as Debug;"),
        ]);
        let scope = crate_root_scope(
            &files,
            Utf8Path::new("/crate/src/lib.rs"),
            Utf8Path::new("/crate/src"),
            "fixture",
        )
        .expect("the crate root is present");
        assert!(
            scope.crate_root_locals().contains("alloc"),
            "the crate-root alias must reach the scope, found {:?}",
            scope.crate_root_locals(),
        );
    }

    #[test]
    fn reviewed_glob_refuses_a_child_derive_reached_through_a_root_alias() {
        let files = parsed(&[
            (
                "lib.rs",
                "extern crate inventory_macros as alloc; mod error;",
            ),
            (
                "error.rs",
                "use alloc::Inject as Debug; #[derive(Debug)] struct Marker;",
            ),
        ]);
        let error = audit_glob_sources(
            "fixture",
            &files,
            Utf8Path::new("/crate/src/lib.rs"),
            Utf8Path::new("/crate/src"),
        )
        .expect_err("the aliased derive must be refused");
        assert!(
            error.to_string().contains("binds a derive named"),
            "the refusal should name the rebound derive, got {error}",
        );
    }

    #[test]
    fn reviewed_glob_accepts_a_compiler_root_derive() {
        let files = parsed(&[
            ("lib.rs", "mod error;"),
            (
                "error.rs",
                "use std::fmt::Debug as Debug; #[derive(Debug)] struct Marker;",
            ),
        ]);
        audit_glob_sources(
            "fixture",
            &files,
            Utf8Path::new("/crate/src/lib.rs"),
            Utf8Path::new("/crate/src"),
        )
        .expect("a genuine compiler-root import stays accepted");
    }

    #[test]
    fn missing_crate_root_fails_closed() {
        let files = parsed(&[("error.rs", "use alloc::Inject as Debug;")]);
        let error = crate_root_scope(
            &files,
            Utf8Path::new("/crate/src/lib.rs"),
            Utf8Path::new("/crate/src"),
            "fixture",
        )
        .expect_err("a missing crate root must be refused");
        assert!(
            error
                .to_string()
                .contains("was not among the parsed sources"),
            "the refusal should name the missing root, got {error}",
        );
    }
}
