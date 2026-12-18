//! Compile-fail fixture: the retired Cargo wrapper attribute keys.
//!
//! Roadmap item 8.3.3 rejected the attribute that would have generated a Cargo
//! external-subcommand wrapper (ADR-0038). Design §4.17 publicized the syntax
//! before that decision, so a reader who copies it must be told the syntax is
//! unsupported rather than have it silently discarded.

use ortho_config::OrthoConfig;
use serde::Deserialize;

#[derive(Deserialize, OrthoConfig)]
#[ortho_config(cargo_subcommand = "demo", cargo_bin = "cargo-demo")]
struct Bad {
    value: u8,
}

/// Compile-fail harness needs a `main`, but compilation stops at the first
/// retired key. The pinned diagnostic is compared verbatim from the sibling
/// `.stderr` file.
fn main() {}
