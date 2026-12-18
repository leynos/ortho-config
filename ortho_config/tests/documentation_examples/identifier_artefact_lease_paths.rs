//! Scratch-directory paths and child-test commands for the lease helpers.
//!
//! The parent and its second test process exchange the scratch directory
//! through one environment variable and the leased target through a file the
//! helper writes before leasing it. These functions are shared by the spawn
//! harness and by tests that drive a child command directly.

use super::INHERITED_LEASE_VARIABLE;
use anyhow::{Context, Result};
use cap_std::{ambient_authority, fs::Dir};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Environment variable naming the scratch directory shared with the child.
const SCRATCH_VARIABLE: &str = "IDENTIFIER_LEASE_SCRATCH";

/// The scratch directory named by the parent, as a path.
pub(crate) fn required_scratch_path() -> Result<PathBuf> {
    let path = std::env::var_os(SCRATCH_VARIABLE)
        .with_context(|| format!("{SCRATCH_VARIABLE} should name the scratch directory"))?;
    Ok(PathBuf::from(path))
}

/// Read the target path the helper announced before leasing it.
pub(crate) fn announced_target(scratch: &Dir) -> Result<PathBuf> {
    Ok(PathBuf::from(
        scratch
            .read_to_string("target.txt")
            .context("read the leased target path")?
            .trim(),
    ))
}

/// Open the scratch directory named by the parent.
pub(crate) fn required_scratch() -> Result<Dir> {
    let path = required_scratch_path()?;
    Dir::open_ambient_dir(&path, ambient_authority())
        .with_context(|| format!("open the scratch directory {}", path.display()))
}

/// Run `test_name` from this binary as an ignored child test.
///
/// `test_name` is qualified by its module path, as `--exact` requires. The
/// inherited-lease marker is removed here, so a caller that wants the helper
/// to adopt the parent's lease must set it explicitly together with the
/// duplicate handle; an ordinary launch cannot inherit the marker from this
/// test process's environment.
pub(crate) fn child_test_command(test_name: &str, scratch: &Path) -> Result<Command> {
    let executable = std::env::current_exe().context("the test binary should have a path")?;
    let mut command = Command::new(executable);
    command
        .args([
            "--ignored",
            "--exact",
            "--quiet",
            "--nocapture",
            "--test-threads=1",
            test_name,
        ])
        .env(SCRATCH_VARIABLE, scratch)
        .env_remove(INHERITED_LEASE_VARIABLE);
    Ok(command)
}
