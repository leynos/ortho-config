//! Isolated copies of the policy fixture manifests for rule-level tests.
//!
//! Each case copies a workspace fixture into a temporary standalone package,
//! rewrites inherited workspace keys and its path dependency, and appends the
//! case's policy TOML before adding an empty `[workspace]` table.

use std::error::Error;

use camino::{Utf8Path, Utf8PathBuf};
use cap_std::ambient_authority;
use cap_std::fs_utf8::Dir;
use tempfile::TempDir;

/// A standalone temporary copy of one policy fixture package.
#[derive(Debug)]
pub(crate) struct IsolatedPolicyPackage {
    /// Keeps the temporary package tree alive.
    pub(crate) _temp: TempDir,
    /// Root directory of the isolated package.
    pub(crate) root: Utf8PathBuf,
}

/// Copies a policy fixture and appends `extra_toml` to its manifest.
pub(crate) fn isolated_policy_package(
    package: &str,
    extra_toml: &str,
) -> Result<IsolatedPolicyPackage, Box<dyn Error + Send + Sync>> {
    let workspace = crate::fixtures::workspace_root()?;
    let source = workspace.join("tests/fixtures").join(package);
    let temp = tempfile::tempdir()?;
    let root = Utf8PathBuf::from_path_buf(temp.path().to_path_buf())
        .map_err(|path| format!("non-UTF-8 temporary path: {}", path.display()))?;
    let ortho_config_path = workspace.join("ortho_config");
    let ortho_config_dependency = ortho_config_path.as_str().replace('\\', "/");
    let source_dir = Dir::open_ambient_dir(&source, ambient_authority())?;
    let root_dir = Dir::open_ambient_dir(&root, ambient_authority())?;
    let manifest_source = source_dir.read_to_string("Cargo.toml")?;
    let manifest = rewrite_manifest(&manifest_source, &ortho_config_dependency);
    root_dir.write(
        "Cargo.toml",
        format!("{manifest}\n{extra_toml}\n[workspace]\n"),
    )?;
    root_dir.create_dir_all(".cargo")?;
    root_dir.write(".cargo/config.toml", "[net]\noffline = true\n")?;
    root_dir.create_dir_all("src")?;
    copy_source_files(&source_dir, &root_dir)?;
    copy_workspace_lockfile(&workspace, &root_dir)?;
    Ok(IsolatedPolicyPackage { _temp: temp, root })
}

/// Copies the workspace lockfile so isolated nested builds reuse locked versions.
fn copy_workspace_lockfile(
    workspace: &Utf8Path,
    root_dir: &Dir,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let workspace_dir = Dir::open_ambient_dir(workspace, ambient_authority())?;
    if workspace_dir.exists("Cargo.lock") {
        workspace_dir.copy("Cargo.lock", root_dir, "Cargo.lock")?;
    }
    Ok(())
}

/// Copies every regular file in the fixture's `src` directory.
fn copy_source_files(source_dir: &Dir, root_dir: &Dir) -> Result<(), Box<dyn Error + Send + Sync>> {
    let source_src = source_dir.open_dir("src")?;
    for directory_entry in source_src.read_dir(".")? {
        let entry = directory_entry?;
        if entry.file_type()?.is_file() {
            let name = entry.file_name()?;
            source_src.copy(name.as_str(), root_dir, Utf8Path::new("src").join(&name))?;
        }
    }
    Ok(())
}

/// Drops inherited workspace keys and points the path dependency at the
/// checkout's `ortho_config` crate.
fn rewrite_manifest(manifest: &str, ortho_config_dependency: &str) -> String {
    manifest
        .lines()
        .filter(|raw_line| {
            let line = raw_line.trim();
            line != "rust-version.workspace = true"
                && line != "[lints]"
                && line != "workspace = true"
        })
        .collect::<Vec<_>>()
        .join("\n")
        .replace(
            "path = \"../../../ortho_config\"",
            &format!("path = \"{ortho_config_dependency}\""),
        )
}
