//! Macro-transcription controls for the publication gate.
//!
//! These trees extend [`super::module_tree`] with the shapes a transcription
//! can hide behind when its tokens are read rather than parsed: a qualified
//! call that is not the prelude macro of its last segment, an identifier with
//! a combining mark, and an attribute applied inside the expansion. Each is a
//! committed tree beside a seventeen-variant decoy, which equals the reviewed
//! total: a gate that ignored the transcription would count the decoy and
//! accept, so the refusal control is non-vacuous. The accepted fixture keeps
//! the compiler's own attributes working, so the refusal stays bounded.

use anyhow::{Result, ensure};
use rstest::rstest;

use super::controls::{ensure_refusal, fixture_root, refusal};
use super::source::count_error_kinds_under;

/// Transcription shapes the macro audit must refuse, each for its own reason.
#[rstest]
// A qualified call such as `crate::provider::assert!` is not the prelude macro
// of that name: the path can reach a local re-export whose expansion splices
// an inventory the walk never reads.
#[case::qualified_nested_macro(
    "qualified_nested_macro",
    "its expansion can declare items this walk cannot read"
)]
// The same qualification applied to an inert item-level name, whose exemption
// only covers the prelude macro the file leaves unbound.
#[case::qualified_inert_macro(
    "qualified_inert_macro",
    "its expansion can declare items this walk cannot read"
)]
// `q̇` is one Rust identifier; a reader that used `char::is_alphanumeric`
// would drop the combining mark, omit the invocation, and accept the decoy.
#[case::combining_identifier_macro(
    "combining_identifier_macro",
    "its expansion can declare items this walk cannot read"
)]
// An attribute applied inside a transcription can replace the annotated item
// with items the source count never reads, exactly as one applied to parsed
// source can.
#[case::attribute_macro_transcription(
    "attribute_macro_transcription",
    "its expansion can declare items this walk cannot read"
)]
// A transcription that emits its own `use` binds a name the call-site check
// never sees; the imported derive can append an inventory under a built-in
// name.
#[case::transcription_import_binding(
    "transcription_import_binding",
    "its expansion can declare items this walk cannot read"
)]
// A keyword before the invocation is not part of its name: `return helper!()`
// invokes `helper`, even when a benign `returnhelper!` also exists.
#[case::keyword_adjacent_macro(
    "keyword_adjacent_macro",
    "its expansion can declare items this walk cannot read"
)]
// A crate-root `extern crate … as alloc` joins the extern prelude, so a child
// module's import through that alias is not the compiler-root import it looks
// like.
#[case::crate_root_alias("crate_root_alias", "binds a derive named")]
// `#[macro_use]` emitted by a transcription imports macros the call-site facts
// never record, so an inert-name call there may reach a splice.
#[case::transcription_macro_use(
    "transcription_macro_use",
    "its expansion can declare items this walk cannot read"
)]
// A module glob can import a macro under `compile_error` from a module this
// crate declares. The exporting module's glob is untraceable, so the export
// guard refuses the shape; the unit control on `Imports::may_bind` pins the
// crate-wide name-set clause separately.
#[case::module_glob_inert_macro(
    "module_glob_inert_macro",
    "cannot trace to the declaration it counts"
)]
// A `#[path]` emitted by a transcription loads a file the walk never reads.
#[case::transcription_path_override(
    "transcription_path_override",
    "its expansion can declare items this walk cannot read"
)]
fn macro_transcription_is_refused(#[case] fixture: &str, #[case] expected: &str) -> Result<()> {
    let root = fixture_root().join("module_tree").join(fixture);

    let error = refusal(count_error_kinds_under(&root).map(|_| ()));
    ensure_refusal(&error, expected)
}

/// A transcription may apply the compiler's own attributes.
///
/// `#[allow]` and `#[derive(Debug)]` are expansions the compiler implements
/// itself, so accepting them keeps the transcription audit from becoming a
/// blanket refusal of every attributed macro.
#[test]
fn transcription_builtin_attributes_are_accepted() -> Result<()> {
    let root = fixture_root().join("module_tree/transcription_builtin_attribute");

    let count = count_error_kinds_under(&root)?;
    ensure!(
        count == 3,
        "the attributed-transcription fixture should count three variants, found {count}",
    );
    Ok(())
}
