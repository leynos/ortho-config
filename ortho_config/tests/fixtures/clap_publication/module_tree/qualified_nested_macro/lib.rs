//! A wrapper whose transcription invokes a qualified item-producing macro.
//!
//! The transcription of `wrapper!` spells no `ErrorKind` and contains no
//! `include!`; its only invocation is `crate::provider::assert!`. The path
//! resolves to a local macro that splices an eighteen-variant inventory, so a
//! gate that recorded only the last segment would trust the prelude name and
//! count the seventeen-variant decoy beside it, which equals the reviewed
//! total.

mod decoy;
mod provider;

/// The module that really declares the inventory this crate exports.
pub mod error {
    /// Invokes the imported macro through its full path.
    macro_rules! wrapper {
        () => {
            crate::provider::assert!();
        };
    }

    wrapper!();
}
