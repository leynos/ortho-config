//! Compile-fail fixture: `project_root_from` naming a field with both CLI
//! spellings disabled.
//!
//! The disabled spellings normalize into the `skip_cli` path, so the field has
//! no parsed argument for the project root to be read from. This mirrors
//! `policy_project_root_from_skipped.rs`; the difference is the spelling that
//! produced the same state, which the diagnostic names so the author knows why
//! the field stopped qualifying.

use ortho_config::OrthoConfig;
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize, OrthoConfig)]
#[ortho_config(
    prefix = "DISABLED_ROOT_",
    discovery(project_root_from = "config_path")
)]
struct DisabledProjectRoot {
    #[ortho_config(cli_long = false, cli_short = false)]
    config_path: Option<PathBuf>,
    #[ortho_config(default = 1)]
    value: u32,
}

fn main() {}
