//! The macro a module glob imports under an inert name.
//!
//! Its transcription spells no `ErrorKind`, so nothing visible in the call or
//! the macro body names the inventory. Only the re-exported name reaches it,
//! which is why the audit must treat a module glob as able to bind any name the
//! crate declares instead of trusting the inert list.

/// Splices the contained inventory into the invoking module.
#[macro_export]
macro_rules! error_inject {
    () => {
        include!("inventory.inc");
    };
}

/// Gives the splice the inert name a module glob would import.
pub use crate::error_inject as compile_error;
