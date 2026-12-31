//! Proves that a new project can depend on `cargo-orthohelp` as a library and
//! name its error type.
//!
//! The `fresh-consumer` workflow builds this file in a new project against the
//! packaged crate, once for each selection in the
//! `[package.metadata.df12.consumer]` table of this crate's `Cargo.toml`. The
//! workspace build and its lockfile don't cover that. The result is never run.

fn main() {
    let _ = std::any::type_name::<cargo_orthohelp::error::OrthohelpError>();
}
