//! A flattened replacement map needs one collection key, which the flattened
//! field does not have.

use ortho_config::OrthoConfig;
use serde::{Deserialize, Serialize};

/// The explicit replacement strategy cannot name the flattened map.
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
struct Root {
    #[serde(flatten)]
    #[ortho_config(skip_cli, merge_strategy = "replace")]
    rules: std::collections::BTreeMap<String, u32>,
}

fn main() {}
