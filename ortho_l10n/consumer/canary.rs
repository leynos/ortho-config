//! Proves that a new project can use `ortho_l10n` and name the language
//! identifier type it re-exports.
//!
//! The `fresh-consumer` workflow builds this file in a new project against the
//! packaged crate, once for each selection in the
//! `[package.metadata.df12.consumer]` table of this crate's `Cargo.toml`. The
//! workspace build and its lockfile don't cover that. The result is never run.

fn main() {
    let none: Option<ortho_l10n::LanguageIdentifier> = None;
    let _ = none;
}
