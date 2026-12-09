//! A wrapper whose transcription invokes a name with a combining mark.
//!
//! `q̇` is one Rust identifier: `q` followed by COMBINING DOT ABOVE (U+0307),
//! which is a valid continuation character. The transcription of `wrapper!`
//! spells no `ErrorKind` and no attribute; it invokes `q̇!`, whose own
//! transcription splices an eighteen-variant inventory. A reader that used
//! `char::is_alphanumeric` would reject the mark, omit the invocation, and
//! accept the seventeen-variant decoy beside it.

mod decoy;

/// The module that really declares the inventory this crate exports.
pub mod error {
    /// Splices the contained inventory into the enclosing module.
    macro_rules! q̇ {
        () => {
            include!("inventory.inc");
        };
    }

    /// Invokes the combining-mark macro from its own transcription.
    macro_rules! wrapper {
        () => {
            q̇!();
        };
    }

    wrapper!();
}
