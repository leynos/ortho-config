//! A module that re-exports an item-producing macro as `compile_error`.
//!
//! `compile_error` is on the audit's inert item list because the prelude macro
//! only reports a diagnostic. The wrapper in `lib.rs` invokes
//! `crate::helper::compile_error!`, and a gate that kept only the last path
//! segment would apply that exemption to an imported macro whose expansion
//! splices a longer inventory.

/// Splices the contained inventory into the calling module.
macro_rules! inject {
    () => {
        include!("inventory.inc");
    };
}

/// Makes the splice reachable under the name of the diagnostic macro.
pub(crate) use self::inject as compile_error;
