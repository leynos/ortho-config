//! Root discovery needs a parsed configuration selector.

use ortho_config::OrthoConfig;
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize, OrthoConfig)]
struct Bad {
    #[ortho_config(skip_cli)]
    config_path: Option<PathBuf>,
    value: u32,
}

fn main() {}
