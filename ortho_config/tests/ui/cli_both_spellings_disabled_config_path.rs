//! Compile-fail fixture: `config_path` cannot disable both CLI spellings.
//!
//! A field with neither spelling is configuration-only, so the generated
//! parser has no `config_path` member for discovery to read. The derive
//! reports the conflict instead of emitting member access on a field the
//! parser struct does not carry.

use ortho_config::OrthoConfig;
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize, OrthoConfig)]
struct Bad {
    #[ortho_config(cli_long = false, cli_short = false)]
    config_path: Option<PathBuf>,
    #[ortho_config(default = 1)]
    value: u32,
}

fn main() {}
