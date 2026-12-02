//! Whether a local item macro's transcription could declare the inventory.
//!
//! A `macro_rules!` body can only produce what its own tokens spell, so the
//! transcription is read for the inventory name; `include!` splices a file the
//! walk never opens, so it is unproven whatever its argument. The lookup lives
//! here so the glob audit's classification and its controls share one module.

use syn::Item;

use super::tokens::{Rendered, identifier_name};
use super::transcription_attrs::{attributes_are_inert, bindings_are_inert};

/// Whether an item macro's transcription could declare the inventory.
///
/// A `macro_rules!` body can only produce what its own tokens spell, so the
/// transcription is read for the name; `include!` splices a file the walk never
/// opens, so it is unproven whatever its argument.
pub(super) fn macro_may_produce_inventory(invocation: &syn::ItemMacro, items: &[Item]) -> bool {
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
    let arguments = invocation.mac.tokens.to_string();
    if invocation.mac.path.is_ident("include") || arguments.contains("ErrorKind") {
        return true;
    }
    // An attribute or a `use` the expansion applies can replace or extend the
    // annotated item, and the arguments can paste either into an item-position
    // parameter, so both are audited. A nested invocation in the arguments is
    // a macro body this walk never reads.
    if !arguments_are_proven(&arguments) {
        return true;
    }
    local_transcription(invocation, items).is_none_or(|tokens| transcription_is_unproven(&tokens))
}

/// Whether an invocation's arguments can contribute nothing the walk cannot read.
///
/// An applied attribute or `use` can replace or extend the annotated item, and
/// a nested invocation is a macro body this walk never reads.
fn arguments_are_proven(arguments: &str) -> bool {
    attributes_are_inert(arguments, &|_: &str| false)
        && bindings_are_inert(arguments)
        && Rendered::of(arguments).invoked_macro_names().is_empty()
}

/// The tokens of the `macro_rules!` definition in scope at `invocation`.
///
/// Definitions are walked in source order, so a later redefinition does not
/// describe an earlier call. `invocation` is the same item the caller borrowed
/// from `items`, which the pointer comparison relies on.
fn local_transcription(invocation: &syn::ItemMacro, items: &[Item]) -> Option<String> {
    let name = invocation.mac.path.get_ident()?;
    let mut current: Option<String> = None;
    for item in items {
        let Item::Macro(candidate) = item else {
            continue;
        };
        if std::ptr::eq(candidate, invocation) {
            return current;
        }
        if !candidate.mac.path.is_ident("macro_rules") {
            continue;
        }
        if candidate
            .ident
            .as_ref()
            .is_some_and(|defined| identifier_name(defined) == identifier_name(name))
        {
            current = Some(candidate.mac.tokens.to_string());
        }
    }
    None
}

/// Whether a local transcription's tokens can reach an unproven shape.
fn transcription_is_unproven(tokens: &str) -> bool {
    // Any invocation reaches a body this walk never reads, whatever its name;
    // rendered calls appear as `name ! (...)`, so the invocation reader rather
    // than a substring test decides.
    tokens.contains("ErrorKind")
        || !Rendered::of(tokens).invoked_macro_names().is_empty()
        || !attributes_are_inert(tokens, &|_: &str| false)
        || !bindings_are_inert(tokens)
}

#[cfg(test)]
mod macro_tests {
    //! Pins the local-transcription lookup the glob audit uses.

    use super::macro_may_produce_inventory;
    use syn::{Item, parse_file};

    fn macro_calls(source: &str) -> Vec<bool> {
        let file = parse_file(source).expect("test source should parse");
        file.items
            .iter()
            .filter_map(|item| match item {
                Item::Macro(invocation) if !invocation.mac.path.is_ident("macro_rules") => {
                    Some(macro_may_produce_inventory(invocation, &file.items))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_benign_local_wrapper_is_proven() {
        let verdicts =
            macro_calls("macro_rules! wrapper { () => { pub struct Marker; }; } wrapper!();");
        assert_eq!(
            verdicts,
            vec![false],
            "a locally defined wrapper with a clean transcription must be accepted, found {verdicts:?}",
        );
    }

    #[test]
    fn an_attributed_wrapper_is_unproven() {
        let verdicts = macro_calls(
            "macro_rules! wrapper { () => { #[foreign::inject] pub struct Marker; }; } wrapper!();",
        );
        assert_eq!(
            verdicts,
            vec![true],
            "an emitted attribute macro can replace the annotated item, found {verdicts:?}",
        );
    }

    #[test]
    fn a_nested_argument_invocation_is_unproven() {
        let verdicts = macro_calls(
            "macro_rules! paste { ($($t:tt)*) => { $($t)* }; } paste!(include!(\"inventory.inc\"));",
        );
        assert_eq!(
            verdicts,
            vec![true],
            "an invocation pasted in as an argument reads a body this walk never sees, found {verdicts:?}",
        );
    }

    #[test]
    fn an_emitted_binding_is_unproven() {
        let verdicts = macro_calls(
            "macro_rules! wrapper { () => { use inventory_macros::Inject as Debug; #[derive(Debug)] pub struct Marker; }; } wrapper!();",
        );
        assert_eq!(
            verdicts,
            vec![true],
            "an emitted import can rebind a built-in derive name, found {verdicts:?}",
        );
    }

    #[test]
    fn a_nested_invocation_is_unproven() {
        let verdicts = macro_calls("macro_rules! wrapper { () => { inner!(); }; } wrapper!();");
        assert_eq!(
            verdicts,
            vec![true],
            "a wrapper that invokes another macro reads a body this walk never sees, found {verdicts:?}",
        );
    }

    #[test]
    fn a_redefinition_describes_the_call_after_it() {
        let verdicts = macro_calls(
            "macro_rules! wrapper { () => { pub struct Marker; }; } \
             macro_rules! wrapper { () => { include!(\"inventory.inc\"); }; } wrapper!();",
        );
        assert_eq!(
            verdicts,
            vec![true],
            "the call after a redefinition expands the later body, found {verdicts:?}",
        );
    }

    #[test]
    fn an_include_wrapper_is_unproven() {
        let verdicts = macro_calls(
            "macro_rules! wrapper { () => { include!(\"inventory.inc\"); }; } wrapper!();",
        );
        assert_eq!(
            verdicts,
            vec![true],
            "a wrapper that splices a file the walk never reads must be refused, found {verdicts:?}",
        );
    }
}
