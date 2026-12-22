//! Compile-fail fixture: the retired `cargo_bin` Cargo wrapper attribute key.
//!
//! Roadmap item 8.3.3 rejected the attribute that would have generated a Cargo
//! external-subcommand wrapper (ADR-0038). The `cargo_bin` key alone must get
//! its own diagnostic pointing at `bin_name`, rather than the sibling key's
//! remedy or a silent discard.

use ortho_config::OrthoConfig;
use serde::Deserialize;

#[derive(Deserialize, OrthoConfig)]
#[ortho_config(cargo_bin = "cargo-demo")]
struct Bad {
    value: u8,
}

/// Compile-fail harness needs a `main`; compilation stops at the retired key.
/// The pinned diagnostic is compared verbatim from the sibling `.stderr` file.
fn main() {}
