//! A module that re-exports an item-producing macro as `assert`.
//!
//! The wrapper in `lib.rs` invokes it through `crate::provider::assert!`, so
//! the call is qualified and carries no `use` binding at the call site. A gate
//! that read only the last path segment would classify it as the standard
//! assertion macro; the path is what tells the compiler it is this one, whose
//! expansion splices an eighteen-variant inventory.

/// Splices the contained inventory into the calling module.
macro_rules! inject {
    () => {
        include!("inventory.inc");
    };
}

/// Makes the splice reachable under the name of an assertion.
pub(crate) use self::inject as assert;
