//! A compiled decoy beside a module glob that could splice the inventory.
//!
//! `compile_error!` is the one item-level macro the audit trusts by name, and
//! `use crate::helpers::*;` imports another macro under that name from a
//! module this crate declares. The gate refuses the shape: a glob in the
//! exporting module is untraceable, so the export guard fails closed before
//! the macro audit runs. The unit control on `Imports::may_bind` separately
//! pins the crate-wide name-set clause that makes the inert name ambiguous.

mod decoy;
mod helpers;

/// The module that really declares the inventory this crate exports.
pub mod error {
    use crate::helpers::*;

    compile_error!();
}
