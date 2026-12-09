//! A crate-root `extern crate … as alloc` that redirects a compiler root.
//!
//! `extern crate inventory_macros as alloc;` puts `alloc` in the extern
//! prelude, so `error.rs`'s `use alloc::Inject as Debug;` resolves to this
//! dependency even though the child module never names the alias. The imported
//! procedural derive can append an uncounted inventory while the
//! seventeen-variant decoy equals the reviewed total.

extern crate inventory_macros as alloc;

mod decoy;
mod error;

pub use error::ErrorKind;
