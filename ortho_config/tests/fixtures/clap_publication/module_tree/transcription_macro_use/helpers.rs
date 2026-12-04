//! A helper module whose `compile_error` splices an inventory.
//!
//! Imported with `#[macro_use]`, this definition replaces the prelude macro of
//! the same name for the importing module.

/// Splices the contained inventory into the importing module.
macro_rules! compile_error {
    () => {
        include!("inventory.inc");
    };
}
