//! A wrapper whose transcription loads its module from a `#[path]` file.
//!
//! The transcription emits `#[path = "inventory.inc"] pub mod error;`, so the
//! compiler loads the contained file this walk never reads. The compiled
//! seventeen-variant decoy equals the reviewed total, and the item list the
//! audit reads has no module declaration at all.

mod decoy;

/// The module that really declares the inventory this crate exports.
pub mod error {
    /// Loads the module from a file the walk never reads.
    macro_rules! wrapper {
        () => {
            #[path = "inventory.inc"]
            pub mod inner;
        };
    }

    wrapper!();
}
