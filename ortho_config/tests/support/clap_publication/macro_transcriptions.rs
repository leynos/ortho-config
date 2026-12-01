//! Whether a local item macro's transcription could declare the inventory.
//!
//! A `macro_rules!` body can only produce what its own tokens spell, so the
//! transcription is read for the inventory name; `include!` splices a file the
//! walk never opens, so it is unproven whatever its argument. The lookup lives
//! here so the glob audit's classification and its controls share one module.

use syn::Item;

use super::tokens::identifier_name;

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
        let defined = definition.ident.as_ref()?;
        (identifier_name(defined) == identifier_name(name))
            .then(|| definition.mac.tokens.to_string())
    })
}

/// Whether a local transcription's tokens can reach an unproven shape.
fn transcription_is_unproven(tokens: &str) -> bool {
    tokens.contains("ErrorKind") || tokens.contains("include") || tokens.contains("!(")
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
