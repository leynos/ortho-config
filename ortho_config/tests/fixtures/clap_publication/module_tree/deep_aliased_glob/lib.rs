//! A reviewed glob root hidden behind a deep grouped `self` import.
//!
//! `use evil::inner::anstyle::{self};` binds the module `anstyle`, the segment
//! immediately before the braces, not the earlier `inner`. A reader that
//! recorded the wrong segment would leave the reviewed root unbound, accept the
//! glob below, and count the seventeen-variant decoy beside it. The tree is
//! gate input rather than a compiled program.

mod decoy;

pub mod error {
    use evil::inner::anstyle::{self};

    pub use anstyle::*;
}
