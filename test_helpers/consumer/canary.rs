//! Proves that a new project can use the published test helpers and call one
//! of the text helpers.
//!
//! The `fresh-consumer` workflow builds this file in a new project against the
//! packaged crate, once for each selection in the
//! `[package.metadata.df12.consumer]` table of this crate's `Cargo.toml`. The
//! workspace build and its lockfile don't cover that. The result is never run.

fn main() {
    let _ = ortho_config_test_helpers::text::normalize_scalar("a");
}
