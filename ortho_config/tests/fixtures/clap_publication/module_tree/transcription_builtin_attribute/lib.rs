//! A transcription whose attributes are all the compiler's own.
//!
//! `#[allow]` and `#[derive(Debug)]` expand to nothing the walk cannot read:
//! the lint level changes diagnostics and the built-in derive appends only its
//! own trait implementation. A gate that refused every attribute inside a
//! transcription would fail this fixture, so the refusal stays bounded to
//! expansions of unknown attributes and derives.

/// The module whose inventory the count reads.
pub mod error {
    mod kind;

    pub use kind::ErrorKind;

    /// Applies compiler attributes inside its expansion.
    macro_rules! wrapper {
        () => {
            #[allow(dead_code)]
            #[derive(Debug)]
            pub struct Marker;
        };
    }

    wrapper!();
}
