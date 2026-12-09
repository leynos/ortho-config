//! A wrapper whose transcription invokes a qualified `compile_error!`.
//!
//! `compile_error` is inert at item level only when the file leaves it to the
//! prelude. Here the call is `crate::helper::compile_error!`, which resolves to
//! a local re-export whose expansion splices an eighteen-variant inventory. A
//! gate that kept only the last path segment would apply the inert exemption
//! to that expansion and count the seventeen-variant decoy instead.

mod decoy;
mod helper;

/// The module that really declares the inventory this crate exports.
pub mod error {
    /// Invokes the imported macro through its full path.
    macro_rules! wrapper {
        () => {
            crate::helper::compile_error!();
        };
    }

    wrapper!();
}
