//! A flattened `Vec` has no collection key of its own, so the implicit append
//! rule cannot accumulate it in a generated layer.

use ortho_config::OrthoConfig;
use serde::{Deserialize, Serialize};

/// The flattened vector would append under a key the configuration never reads.
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
struct Root {
    #[serde(flatten)]
    #[ortho_config(skip_cli)]
    values: Vec<String>,
}

fn main() {}
