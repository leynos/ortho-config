//! Configuration-only fields coexist with the generated selector.

use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize, ortho_config::OrthoConfig)]
struct Settings {
    #[ortho_config(skip_cli)]
    workers: Vec<String>,
    value: u32,
}

fn main() {}
