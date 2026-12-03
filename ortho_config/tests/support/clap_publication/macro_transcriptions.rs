//! Whether a local item macro's transcription could declare the inventory.
//!
//! A `macro_rules!` body can only produce what its own tokens spell, so the
//! transcription is read for the inventory name; `include!` splices a file the
//! walk never opens, so it is unproven whatever its argument. The lookup lives
//! here so the glob audit's classification and its controls share one module.

use syn::{Attribute, Item};

use super::audit::path_names;
use super::imports::Imports;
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
    let imports = Imports::of(items);
    let may_bind = |name: &str| imports.explicit_names().any(|bound| bound == name);
    if invocation.mac.path.is_ident("include") || arguments.contains("ErrorKind") {
        return true;
    }
    // An attribute or a `use` the expansion applies can replace or extend the
    // annotated item, and the arguments can paste either into an item-position
    // parameter, so both are audited. A nested invocation in the arguments is
    // a macro body this walk never reads.
    if !arguments_are_proven(&arguments, &may_bind) {
        return true;
    }
    local_transcription(invocation, items)
        .is_none_or(|tokens| transcription_is_unproven(&tokens, &may_bind))
}

/// Whether an invocation's arguments can contribute nothing the walk cannot read.
///
/// An applied attribute or `use` can replace or extend the annotated item, and
/// a nested invocation is a macro body this walk never reads.
fn arguments_are_proven(arguments: &str, may_bind: &dyn Fn(&str) -> bool) -> bool {
    attributes_are_inert(arguments, may_bind)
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
        if defines_macro(candidate, name) {
            // A conditional definition may not exist for the compiler, which
            // then expands whichever other definition applies, so the body in
            // scope cannot be read from the parse and the lookup fails closed.
            if definition_is_conditional(&candidate.attrs) {
                return None;
            }
            current = Some(candidate.mac.tokens.to_string());
        }
    }
    None
}

/// Whether one `macro_rules!` item defines the name being called.
fn defines_macro(candidate: &syn::ItemMacro, name: &syn::Ident) -> bool {
    candidate
        .ident
        .as_ref()
        .is_some_and(|defined| identifier_name(defined) == identifier_name(name))
}

/// Whether an attribute makes the definition's existence conditional.
fn definition_is_conditional(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        path_names(attribute.path(), "cfg") || path_names(attribute.path(), "cfg_attr")
    })
}

/// Whether a local transcription's tokens can reach an unproven shape.
fn transcription_is_unproven(tokens: &str, may_bind: &dyn Fn(&str) -> bool) -> bool {
    // Any invocation reaches a body this walk never reads, whatever its name;
    // rendered calls appear as `name ! (...)`, so the invocation reader rather
    // than a substring test decides. A call-site import that rebinds a built-in
    // derive makes the emitted `#[derive(Debug)]` an imported macro.
    tokens.contains("ErrorKind")
        || !Rendered::of(tokens).invoked_macro_names().is_empty()
        || !attributes_are_inert(tokens, may_bind)
        || !bindings_are_inert(tokens)
}

#[cfg(test)]
mod macro_tests {
    //! Pins the local-transcription lookup the glob audit uses.

    use super::macro_may_produce_inventory;
    use rstest::rstest;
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

    /// The verdict for each wrapper shape the glob audit must classify.
    #[rstest]
    // A locally defined wrapper with a clean transcription is accepted.
    #[case::benign(
        "macro_rules! wrapper { () => { pub struct Marker; }; } wrapper!();",
        false,
        "a locally defined wrapper with a clean transcription must be accepted"
    )]
    // An emitted attribute macro can replace the annotated item.
    #[case::attributed(
        "macro_rules! wrapper { () => { #[foreign::inject] pub struct Marker; }; } wrapper!();",
        true,
        "an emitted attribute macro can replace the annotated item"
    )]
    // An invocation pasted in as an argument reads a body the walk never sees.
    #[case::nested_argument(
        "macro_rules! paste { ($($t:tt)*) => { $($t)* }; } paste!(include!(\"inventory.inc\"));",
        true,
        "an invocation pasted in as an argument reads a body this walk never sees"
    )]
    // An emitted import can rebind a built-in derive name.
    #[case::emitted_binding(
        "macro_rules! wrapper { () => { use inventory_macros::Inject as Debug; #[derive(Debug)] pub struct Marker; }; } wrapper!();",
        true,
        "an emitted import can rebind a built-in derive name"
    )]
    // A call-site import rebinding `Debug` makes the emitted derive imported.
    #[case::call_site_binding(
        "use inventory_macros::Inject as Debug; macro_rules! wrapper { () => { #[derive(Debug)] pub struct Marker; }; } wrapper!();",
        true,
        "a call-site import that rebinds a built-in derive makes the attribute imported"
    )]
    // A wrapper that invokes another macro reads a body this walk never sees.
    #[case::nested_invocation(
        "macro_rules! wrapper { () => { inner!(); }; } wrapper!();",
        true,
        "a wrapper that invokes another macro reads a body this walk never sees"
    )]
    // The call after a redefinition expands the later body.
    #[case::redefinition(
        "macro_rules! wrapper { () => { pub struct Marker; }; } macro_rules! wrapper { () => { include!(\"inventory.inc\"); }; } wrapper!();",
        true,
        "the call after a redefinition expands the later body"
    )]
    // A `cfg`-gated redefinition may not exist for the compiler, so the body
    // in scope is unknowable and the call must be refused.
    #[case::presence_gated_redefinition(
        "macro_rules! wrapper { () => { pub enum ErrorKind { A } }; } #[cfg(any())] macro_rules! wrapper { () => { pub struct Marker; }; } wrapper!();",
        true,
        "a cfg-gated redefinition makes the definition in scope unknowable"
    )]
    // The same gate applied through `cfg_attr` is just as conditional.
    #[case::cfg_attr_gated_redefinition(
        "macro_rules! wrapper { () => { pub enum ErrorKind { A } }; } #[cfg_attr(all(), cfg(any()))] macro_rules! wrapper { () => { pub struct Marker; }; } wrapper!();",
        true,
        "a cfg_attr-gated redefinition makes the definition in scope unknowable"
    )]
    // A wrapper that splices a file the walk never reads must be refused.
    #[case::include(
        "macro_rules! wrapper { () => { include!(\"inventory.inc\"); }; } wrapper!();",
        true,
        "a wrapper that splices a file the walk never reads must be refused"
    )]
    fn wrapper_verdicts(#[case] source: &str, #[case] expected: bool, #[case] message: &str) {
        let verdicts = macro_calls(source);
        assert_eq!(verdicts, vec![expected], "{message}, found {verdicts:?}");
    }
}
