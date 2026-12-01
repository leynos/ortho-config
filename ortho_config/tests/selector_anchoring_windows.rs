//! Windows selector forms must not fall back to process state.
//!
//! A selector is resolved against the injected environment source's working
//! directory. Two Windows spellings can escape that boundary if treated
//! carelessly: `C:chosen.toml` (drive-relative, resolved by Windows against the
//! process's per-drive directory) and `\chosen.toml` (rooted on whatever drive
//! the source directory names). The first cannot be anchored and must fail
//! closed; the second can be anchored through the source directory's prefix.
//!
//! These cases are Windows-only because the path forms do not exist elsewhere.

#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Result, anyhow, ensure};
use ortho_config::{ConfigDiscovery, MapEnv};

/// A source holding fixture variables but unable to report a working directory.
#[derive(Debug)]
struct NoWorkingDirectory(MapEnv);

impl ortho_config::EnvSource for NoWorkingDirectory {
    fn get(&self, key: &str) -> Option<std::ffi::OsString> {
        ortho_config::EnvSource::get(&self.0, key)
    }

    fn current_dir(&self) -> std::io::Result<PathBuf> {
        Err(std::io::Error::other("deleted"))
    }
}

/// Build discovery whose only candidate source is `DEMO_CONFIG`.
fn selector_discovery(source: impl ortho_config::EnvSource + 'static) -> ConfigDiscovery {
    ConfigDiscovery::builder("demo")
        .clear_project_roots()
        .env_var("DEMO_CONFIG")
        .env_source(Arc::new(source))
        .build()
}

/// Assert that `discovery` fails with a file error naming `expected`.
///
/// The diagnostic must also name the actual reason: "cannot report a working
/// directory" and "drive-relative" call for different operator responses, and a
/// drive-relative value is rejected before the source is even queried.
fn expect_required_error(discovery: &ConfigDiscovery, expected: &Path, reason: &str) -> Result<()> {
    let outcome = discovery.load_first_partitioned();
    ensure!(
        outcome.figment.is_none(),
        "no candidate should load for {}",
        expected.display()
    );
    ensure!(
        outcome.required_errors.len() == 1,
        "the selector should be one required error, got {}",
        outcome.required_errors.len()
    );
    match discovery.load_first() {
        Ok(_) => Err(anyhow!(
            "an unanchorable selector must not be satisfied by any file"
        )),
        Err(error) => {
            ensure!(
                matches!(&*error, ortho_config::OrthoError::File { path, .. } if path == expected),
                "expected a file error naming {}, got {error:?}",
                expected.display()
            );
            ensure!(
                format!("{error:?}").contains(reason),
                "expected the diagnostic to mention {reason}, got {error:?}"
            );
            Ok(())
        }
    }
}

/// `C:chosen.toml` is drive-relative and cannot be anchored to the source.
///
/// The source reports a usable directory on `C:`, which is exactly the trap:
/// the path looks relative to that drive, but Windows resolves it against the
/// process's per-drive working directory, not the directory the source named.
#[test]
fn a_drive_relative_selector_is_a_required_failure() -> Result<()> {
    let source = MapEnv::new()
        .with_current_dir(r"C:\fixture")
        .with_var("DEMO_CONFIG", r"C:chosen.toml");
    let discovery = selector_discovery(source);
    expect_required_error(&discovery, Path::new(r"C:chosen.toml"), "drive-relative")
}

/// A drive-relative selector still fails when the source has no directory.
#[test]
fn a_drive_relative_selector_fails_without_a_source_directory() -> Result<()> {
    let source = NoWorkingDirectory(MapEnv::new().with_var("DEMO_CONFIG", r"C:chosen.toml"));
    let discovery = selector_discovery(source);
    expect_required_error(&discovery, Path::new(r"C:chosen.toml"), "drive-relative")
}

/// `\chosen.toml` is anchored to the source directory's own drive.
///
/// `join` keeps the directory's prefix and replaces the rest, so the resolved
/// path is a function of the source alone. The candidate assertion is the
/// discriminating one: returning the path unchanged would leave the drive to
/// the process.
#[test]
fn a_rooted_selector_uses_the_source_directorys_drive() -> Result<()> {
    let source = MapEnv::new()
        .with_current_dir(r"C:\fixture")
        .with_var("DEMO_CONFIG", r"\chosen.toml");
    let discovery = selector_discovery(source);

    let candidates = discovery.candidates();
    ensure!(
        candidates.first().map(PathBuf::as_path) == Some(Path::new(r"C:\chosen.toml")),
        "the rooted selector should resolve on the source drive, got {candidates:?}"
    );
    Ok(())
}

/// A rooted selector cannot be anchored when the source reports no directory.
#[test]
fn a_rooted_selector_fails_without_a_source_directory() -> Result<()> {
    let source = NoWorkingDirectory(MapEnv::new().with_var("DEMO_CONFIG", r"\chosen.toml"));
    let discovery = selector_discovery(source);
    expect_required_error(
        &discovery,
        Path::new(r"\chosen.toml"),
        "cannot report a working directory",
    )
}

/// A rooted selector fails when the source directory has no prefix.
///
/// The source did report a directory, but a drive-less one. Joining a rooted
/// value to it would leave the value drive-less and therefore dependent on the
/// process's current drive, so the selector is refused — and the diagnostic
/// must name the real reason, not claim the source had no directory.
#[test]
fn a_rooted_selector_without_a_directory_prefix_reports_that_reason() -> Result<()> {
    let source = MapEnv::new()
        .with_current_dir(r"\workspace")
        .with_var("DEMO_CONFIG", r"\chosen.toml");
    let discovery = selector_discovery(source);
    expect_required_error(
        &discovery,
        Path::new(r"\chosen.toml"),
        "no drive or share prefix",
    )
}
