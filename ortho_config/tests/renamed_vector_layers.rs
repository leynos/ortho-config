//! A renamed vector accumulates across defaults, file, environment, and CLI.
//!
//! The final configuration type reads `appended`, while the CLI field is still
//! `extra_values`. Every layer must reach the same append accumulator and
//! preserve precedence order.

use anyhow::{Result, anyhow, ensure};
use cap_std::{ambient_authority, fs::Dir};
use ortho_config::{MapEnv, OrthoConfig};
use serde::{Deserialize, Serialize};
use std::{ffi::OsString, sync::Arc};

/// A vector whose configuration key differs from its Rust identifier.
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "RVL_")]
struct RenamedVector {
    #[serde(rename = "appended")]
    #[ortho_config(default = vec![String::from("def")], merge_strategy = "append")]
    extra_values: Vec<String>,
}

/// Every layer contributes under the renamed key, in precedence order.
#[test]
fn renamed_vector_appends_across_all_four_layers() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let cap = Dir::open_ambient_dir(dir.path(), ambient_authority())?;
    cap.write("config.toml", b"appended = [\"file\"]\n")?;
    let path = dir.path().join("config.toml");

    let env = MapEnv::new()
        .with_current_dir(dir.path())
        .with_var("XDG_CONFIG_DIRS", dir.path().as_os_str())
        .with_var("RVL_CONFIG_PATH", path.as_os_str())
        .with_var("RVL_APPENDED", "[\"env\"]");
    let source = Arc::new(env);
    let args: Vec<OsString> = ["prog", "--extra-values", "cli"]
        .iter()
        .map(OsString::from)
        .collect();

    let config = RenamedVector::load_from_iter_with_sources(args, source.clone(), source)
        .map_err(|err| anyhow!(err))?;
    ensure!(
        config.extra_values == ["def", "file", "env", "cli"],
        "expected every layer to append under the renamed key, got {:?}",
        config.extra_values
    );
    Ok(())
}
