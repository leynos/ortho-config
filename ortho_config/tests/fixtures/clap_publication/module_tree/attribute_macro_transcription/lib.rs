//! A wrapper whose transcription applies an item-producing attribute.
//!
//! The transcription of `wrapper!` spells no `ErrorKind`, invokes no macro, and
//! contains only an attribute macro and a struct declaration. Expanding the
//! wrapper lets the attribute macro replace that item with an inventory the
//! source count never reads, while the seventeen-variant decoy beside it equals
//! the reviewed total.

mod decoy;

/// The module that really declares the inventory this crate exports.
pub mod error {
    /// Applies a procedural attribute to the item it annotates.
    macro_rules! wrapper {
        () => {
            #[inventory_macros::inject]
            pub struct Marker;
        };
    }

    wrapper!();
}
