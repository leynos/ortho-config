//! Temporary module trees shared by generated controls and Unix symlink tests.

use anyhow::{Context, Result};
use camino::Utf8Path;
use cap_std::ambient_authority;
use cap_std::fs_utf8::Dir;
use tempfile::TempDir;

/// A tree staged in a fresh temporary directory.
///
/// The directory handle owns the temporary directory for as long as the test
/// needs it, so the tree is removed even when an assertion fails.
pub(super) fn staged_tree() -> Result<(TempDir, Dir)> {
    let directory = TempDir::new().context("create a directory for a module tree")?;
    let root = Utf8Path::from_path(directory.path())
        .context("the temporary directory should be valid UTF-8")?;
    let tree = Dir::open_ambient_dir(root, ambient_authority())
        .with_context(|| format!("open {root} to stage a module tree"))?;
    Ok((directory, tree))
}

/// The directory the staged tree sits in, for a walk that needs a path.
pub(super) fn staged_root(directory: &TempDir) -> Result<&Utf8Path> {
    Utf8Path::from_path(directory.path()).context("the temporary directory should be valid UTF-8")
}
