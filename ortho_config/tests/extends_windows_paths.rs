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

/// Write a child with a drive-relative `extends` and a valid fallback.
fn write_fixtures(dir: &Path) -> Result<(PathBuf, PathBuf)> {
    let cap =
        Dir::open_ambient_dir(dir, ambient_authority()).context("open the fixture directory")?;
    cap.write("child.toml", b"extends = \"C:base.toml\"\nvalue = 1\n")
        .context("write the child configuration")?;
    cap.write("fallback.toml", b"value = 2\n")
        .context("write the fallback configuration")?;
    Ok((dir.join("child.toml"), dir.join("fallback.toml")))
}

/// Discovery with the required child and an optional valid fallback.
fn child_discovery(child: &Path, fallback: &Path) -> ConfigDiscovery {
    ConfigDiscovery::builder("demo")
        .clear_project_roots()
        .add_required_path(child)
        .add_explicit_path(fallback)
        .env_source(Arc::new(MapEnv::new()))
        .build()
}

/// Assert the error names the child file and the drive-relative reason.
///
/// The loader canonicalises before resolving the parent, so on Windows a
/// temporary directory carrying an 8.3 short name (`RUNNER~1`) is reported in
/// its long form. Compare canonical forms for the same reason.
fn assert_drive_relative_extends(error: &ortho_config::OrthoError, child: &Path) -> Result<()> {
    let expected = ortho_config::file::canonicalise(child)
        .map_err(|err| anyhow!("canonicalise {}: {err}", child.display()))?;
    ensure!(
        matches!(error, ortho_config::OrthoError::File { path, .. } if path == &expected),
        "expected a file error naming {}, got {error:?}",
        expected.display()
    );
    ensure!(
        format!("{error:?}").contains("drive-relative"),
        "expected a drive-relative reason, got {error:?}"
    );
    Ok(())
}

/// `load_first` reports the drive-relative parent even when a fallback loads.
///
/// The fallback is what distinguishes a required failure from a failed walk:
/// the walk must both keep the fallback's value and surface the missing
/// parent, rather than treating the fallback as a substitute.
#[test]
fn load_first_rejects_a_drive_relative_extends_value() -> Result<()> {
    let temp = tempfile::tempdir().context("create the fixture directory")?;
    let (child, fallback) = write_fixtures(temp.path())?;
    let discovery = child_discovery(&child, &fallback);

    let outcome = discovery.load_first_partitioned();
    ensure!(
        outcome.figment.is_some(),
        "the explicit fallback should still load"
    );
    ensure!(
        outcome.required_errors.len() == 1,
        "expected one required error, got {}",
        outcome.required_errors.len()
    );
    let error = outcome
        .required_errors
        .first()
        .ok_or_else(|| anyhow!("the drive-relative parent should be a required error"))?;
    assert_drive_relative_extends(error.as_ref(), &child)?;
    match discovery.load_first() {
        Ok(_) => Err(anyhow!(
            "the fallback must not discharge the required child's failure"
        )),
        Err(required_error) => assert_drive_relative_extends(required_error.as_ref(), &child),
    }
}

/// Chain composition keeps the fallback layer and the required failure.
#[test]
fn composition_rejects_a_drive_relative_extends_value() -> Result<()> {
    let temp = tempfile::tempdir().context("create the fixture directory")?;
    let (child, fallback) = write_fixtures(temp.path())?;
    let discovery = child_discovery(&child, &fallback);

    let outcome = discovery.compose_layers();
    ensure!(
        outcome.value.len() == 1,
        "the fallback should contribute one layer, got {}",
        outcome.value.len()
    );
    ensure!(
        outcome.required_errors.len() == 1,
        "expected one required error, got {}",
        outcome.required_errors.len()
    );
    let error = outcome
        .required_errors
        .first()
        .ok_or_else(|| anyhow!("the drive-relative parent should be a required error"))?;
    assert_drive_relative_extends(error.as_ref(), &child)
}
