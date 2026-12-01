//! A drive-relative `extends` value must not escape the selected file.
//!
//! `extends = "C:base.toml"` has a drive prefix but no root. `Path::join`
//! returns such a value unchanged instead of combining it with the containing
//! file's directory, and Windows then resolves it against that drive's process
//! working directory. An explicit selector could therefore load — or fail to
//! load — a file outside the tree it selected, hiding the real `extends`
//! defect. Both loading routes must report it instead.
//!
//! The fixtures are Windows-only because the path shape does not exist
//! elsewhere.

#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context as _, Result, anyhow, ensure};
use cap_std::{ambient_authority, fs::Dir};
use ortho_config::{ConfigDiscovery, MapEnv};

/// Write a child configuration whose `extends` is drive-relative.
fn write_child(dir: &Path) -> Result<PathBuf> {
    let cap =
        Dir::open_ambient_dir(dir, ambient_authority()).context("open the fixture directory")?;
    cap.write("child.toml", b"extends = \"C:base.toml\"\nvalue = 1\n")
        .context("write the child configuration")?;
    Ok(dir.join("child.toml"))
}

/// Discovery whose only candidate is the required child file.
fn child_discovery(child: &Path) -> ConfigDiscovery {
    ConfigDiscovery::builder("demo")
        .clear_project_roots()
        .add_required_path(child)
        .env_source(Arc::new(MapEnv::new()))
        .build()
}

/// Assert the error names the child file and the drive-relative reason.
fn assert_drive_relative_extends(error: &ortho_config::OrthoError, child: &Path) -> Result<()> {
    ensure!(
        matches!(error, ortho_config::OrthoError::File { path, .. } if path == child),
        "expected a file error naming {}, got {error:?}",
        child.display()
    );
    ensure!(
        format!("{error:?}").contains("drive-relative"),
        "expected a drive-relative reason, got {error:?}"
    );
    Ok(())
}

/// `load_first` reports the drive-relative parent as a required failure.
#[test]
fn load_first_rejects_a_drive_relative_extends_value() -> Result<()> {
    let temp = tempfile::tempdir().context("create the fixture directory")?;
    let child = write_child(temp.path())?;
    let discovery = child_discovery(&child);

    let outcome = discovery.load_first_partitioned();
    ensure!(
        outcome.figment.is_none(),
        "a drive-relative parent must not produce a configuration"
    );
    let error = outcome
        .required_errors
        .first()
        .ok_or_else(|| anyhow!("the drive-relative parent should be a required error"))?;
    assert_drive_relative_extends(error.as_ref(), &child)
}

/// Chain composition reports the same failure as a required error.
#[test]
fn composition_rejects_a_drive_relative_extends_value() -> Result<()> {
    let temp = tempfile::tempdir().context("create the fixture directory")?;
    let child = write_child(temp.path())?;
    let discovery = child_discovery(&child);

    let outcome = discovery.compose_layers();
    ensure!(
        outcome.value.is_empty(),
        "a drive-relative parent must contribute no layers"
    );
    ensure!(
        outcome.required_errors.len() == 1,
        "expected one required error, got {}",
        outcome.required_errors.len()
    );
    assert_drive_relative_extends(outcome.required_errors[0].as_ref(), &child)
}
