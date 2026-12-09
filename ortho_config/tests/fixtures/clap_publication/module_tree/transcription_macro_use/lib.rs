//! A wrapper whose transcription imports a module's macros with `macro_use`.
//!
//! The transcription emits `#[macro_use] mod helpers;` into `mod error`. The
//! item list the audit reads has no such declaration, so the call-site facts
//! never see the import, and `helpers.rs` may define `compile_error` as a
//! splice. The seventeen-variant decoy beside the module equals the reviewed
//! total, and the walk's own `macro_use` controls read parsed source, not a
//! transcription.

mod decoy;

/// The module that really declares the inventory this crate exports.
pub mod error {
    /// Imports the helper module's macros into this scope.
    macro_rules! wrapper {
        () => {
            #[macro_use]
            mod helpers;
        };
    }

    wrapper!();
}
