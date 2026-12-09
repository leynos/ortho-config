//! A wrapper whose transcription imports a derive before applying it.
//!
//! The transcription of `wrapper!` emits `use inventory_macros::Inject as
//! Debug;` and then `#[derive(Debug)]`. The call-site binding check reads the
//! unexpanded item list, where that import does not exist, so the derive name
//! looks like the compiler's own. The imported procedural derive can append an
//! uncounted inventory, while the seventeen-variant decoy beside the module
//! equals the reviewed total.

mod decoy;

/// The module that really declares the inventory this crate exports.
pub mod error {
    /// Imports a procedural derive under a built-in name, then applies it.
    macro_rules! wrapper {
        () => {
            use inventory_macros::Inject as Debug;
            #[derive(Debug)]
            pub struct Marker;
        };
    }

    wrapper!();
}
