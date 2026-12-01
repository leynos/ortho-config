//! Fixtures for the Windows path-shape suite.
//!
//! Split from `injected_windows_paths.rs` to keep each file inside the
//! repository's 400-line ceiling. Every expectation is stated as a literal
//! rather than shared with the Unix suites' helper, so the Windows rule has an
//! independent witness.

#![cfg(windows)]

use anyhow::{Context as _, Result, anyhow, ensure};
use cap_std::{ambient_authority, fs::Dir};
use ortho_config::{ConfigDiscovery, MapEnv};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// The application name the fixtures discover under.
///
/// Stated here rather than shared with `support/discovery_builder.rs`: that
/// helper is included by the suites that run on every platform, and its
/// presence here would leave dead code in the Windows build of this binary.
pub const APP: &str = "demo";

/// The selector variable the fixtures read.
pub const SELECTOR: &str = "DEMO_CONFIG";

/// The single deterministic project root.
pub const PROJECT_ROOT: &str = "/workspace";

/// The dotfile `ConfigDiscoveryBuilder` derives for [`APP`].
pub const DOTFILE: &str = ".demo.toml";

/// Candidates generated for one base directory, in the order discovery emits.
///
/// Mirrors `ConfigDiscovery::candidates_for_base` under the features this
/// suite is built with. Stated separately from the Unix suites' helper so the
/// Windows rule has an independent witness.
pub fn base_group(directory: &str) -> Vec<PathBuf> {
    let base = PathBuf::from(directory);
    let nested = base.join(APP);

    // Built from cfg-gated element groups rather than extended onto a `mut`
    // vector: with both format features disabled the extensions vanish and an
    // unused `mut` fails a gate that denies warnings.
    [
        vec![nested.join("config.toml"), base.join(DOTFILE)],
        #[cfg(feature = "json5")]
        vec![nested.join("config.json"), nested.join("config.json5")],
        #[cfg(feature = "yaml")]
        vec![nested.join("config.yaml"), nested.join("config.yml")],
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The home candidates: the `.config` group, then the dotfile beside the home.
pub fn home_group(directory: &str) -> Vec<PathBuf> {
    let home = PathBuf::from(directory);
    let mut group = base_group(&home.join(".config").to_string_lossy());
    group.push(home.join(DOTFILE));
    group
}

/// The tail every case shares: Windows application data, home, then the
/// project root's dotfile.
///
/// No `XDG_CONFIG_HOME` or `XDG_CONFIG_DIRS` is set, so the XDG rung
/// contributes nothing: the Unix default `/etc/xdg` does not exist on this
/// platform, and `push_default_xdg` is deliberately a no-op here.
pub fn tail(appdata: &str, localappdata: &str, home: &str) -> Vec<PathBuf> {
    let mut expected = base_group(appdata);
    expected.extend(base_group(localappdata));
    expected.extend(home_group(home));
    expected.push(PathBuf::from(PROJECT_ROOT).join(DOTFILE));
    expected
}

/// A `MapEnv` naming the Windows base directories and a home.
pub fn env() -> MapEnv {
    MapEnv::new()
        .with_var("APPDATA", r"D:\appdata")
        .with_var("LOCALAPPDATA", r"D:\localappdata")
        .with_var("HOME", r"C:\home")
}

/// Discover from `env`, pinned to `working_dir`.
pub fn candidates_in(env: MapEnv, working_dir: &str) -> Vec<PathBuf> {
    ConfigDiscovery::builder(APP)
        .env_var(SELECTOR)
        .clear_project_roots()
        .add_project_root(Path::new(PROJECT_ROOT))
        .env_source(Arc::new(env.with_current_dir(working_dir)))
        .build()
        .candidates()
}

/// The expected list for a selector case: the selector, then the shared tail.
pub fn with_selector(selector: &str) -> Vec<PathBuf> {
    let mut expected = vec![PathBuf::from(selector)];
    expected.extend(tail(r"D:\appdata", r"D:\localappdata", r"C:\home"));
    expected
}

/// Create a temporary directory whose path starts with a disk prefix.
///
/// A drive-relative path can only be built from a disk prefix, and this test's
/// subject is exactly that shape. `tempfile` chooses its root from `%TEMP%`,
/// which a host may point at a UNC share; the fallback keeps the fixture on the
/// volume the test binary itself lives on, which is a disk wherever the build
/// produced one. A host with neither yields a clear error rather than a
/// discovery failure.
pub fn disk_backed_tempdir() -> Result<tempfile::TempDir> {
    let candidate = tempfile::tempdir().context("create the temporary directory")?;
    if has_disk_prefix(candidate.path()) {
        return Ok(candidate);
    }

    let binary = std::env::current_exe().context("locate the test binary")?;
    let fallback = binary.parent().ok_or_else(|| {
        anyhow!(
            "the test binary has no parent directory: {}",
            binary.display()
        )
    })?;
    let dir = tempfile::tempdir_in(fallback)
        .with_context(|| format!("create a temporary directory under {}", fallback.display()))?;
    ensure!(
        has_disk_prefix(dir.path()),
        "no disk-backed temporary directory is available for the fixture"
    );
    Ok(dir)
}

/// Report whether `path` begins with a disk prefix such as `C:`.
pub fn has_disk_prefix(path: &Path) -> bool {
    matches!(
        path.components().next(),
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), std::path::Prefix::Disk(_))
    )
}

/// Write `name` into `dir`, returning its full path.
///
/// The path is the temporary directory's own spelling, so a drive-less or
/// drive-relative rewrite of it names the same file on the same drive.
pub fn write_fixture(dir: &Path, name: &str) -> Result<PathBuf> {
    let cap =
        Dir::open_ambient_dir(dir, ambient_authority()).context("open the temporary directory")?;
    cap.write(name, br#"recipient = "windows""#)
        .context("write the fixture")?;
    Ok(dir.join(name))
}

/// Rewrite a fully qualified path as a drive-less rooted one.
///
/// `C:\a\b` becomes `\a\b`. The result names the same file on that drive, so it
/// loads only when discovery anchors it to a directory on the same drive.
pub fn drop_prefix(path: &Path) -> Result<PathBuf> {
    let mut components = path.components();
    ensure!(
        matches!(components.next(), Some(Component::Prefix(_))),
        "the path must begin with a drive prefix: {}",
        path.display()
    );
    ensure!(
        matches!(components.next(), Some(Component::RootDir)),
        "the path must continue with a root: {}",
        path.display()
    );
    Ok(std::iter::once(Component::RootDir)
        .chain(components)
        .collect())
}

/// Rewrite a fully qualified path as a drive-relative one.
///
/// `C:\a\b` becomes `C:a\b`. Windows resolves it against the process's current
/// directory on that drive, so discovery must refuse it.
pub fn drive_relative_to(path: &Path) -> Result<PathBuf> {
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return Err(anyhow!(
            "the path must begin with a drive prefix: {}",
            path.display()
        ));
    };
    // Only a disk prefix (`C:`) can be drive-relative. A UNC or verbatim
    // prefix keeps a root of its own, so dropping `RootDir` would leave a
    // fully qualified path and the test would assert the wrong shape. A
    // runner whose `%TEMP%` is a UNC share would otherwise fail here for a
    // reason unrelated to the rule under test.
    ensure!(
        matches!(prefix.kind(), std::path::Prefix::Disk(_)),
        "the temporary directory must be on a drive, got {}",
        path.display()
    );
    ensure!(
        matches!(components.next(), Some(Component::RootDir)),
        "the path must continue with a root: {}",
        path.display()
    );
    Ok(std::iter::once(Component::Prefix(prefix))
        .chain(components)
        .collect())
}
