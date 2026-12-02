//! Rejects a positional index the documentation IR cannot store.
//!
//! `CliMetadata.positional.index` is a `u16`, so an explicit index above
//! 65535 cannot be represented and must be a compile-time error.

use ortho_config::OrthoConfig;

#[derive(clap::Parser, serde::Deserialize, serde::Serialize, OrthoConfig)]
struct Overflow {
    #[arg(index = 65536)]
    input: String,
}

fn main() {}
