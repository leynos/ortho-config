//! Shared helpers for file module tests along with focused submodules.

use super::canonicalise;
use super::path::normalize_cycle_key;
use anyhow::{Context, Result};
// The `anyhow!` macro is only used by the Unix-only symlink regression.
#[cfg(unix)]
use anyhow::anyhow;
use cap_std::ambient_authority;
use cap_std::fs::Dir;
use rstest::fixture;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

mod byte_limit;
mod extends_boundary_tests;
mod extends_chain_builder;
pub(super) mod extends_tests;
pub(super) mod normalise_tests;
pub(super) mod path_tests;
#[cfg(feature = "yaml")]
mod yaml_budget;
#[cfg(feature = "yaml")]
mod yaml_budget_proptests;
#[cfg(not(feature = "yaml"))]
mod yaml_disabled_tests;
#[cfg(feature = "yaml")]
pub(super) mod yaml_tests;

/// Derive a canonical `(root, current)` pair from an arbitrary root path.
///
/// The canonicalizer is a parameter rather than a direct call to
/// [`canonicalise`] so a test can substitute a failing implementation and
/// assert on the resulting error chain; production callers use the real one.
fn canonical_root_and_current_with<F>(
    root_path: &Path,
    canonicalise_fn: F,
) -> Result<(PathBuf, PathBuf)>
where
    F: FnOnce(&Path) -> crate::OrthoResult<PathBuf>,
{
    let root = canonicalise_fn(root_path)
        .map_err(anyhow::Error::new)
        .context("canonicalise configuration root directory")?;
    let current = root.join("config.toml");
    Ok((root, current))
}

/// Per-test isolation root for file-module tests.
///
/// The [`TempDir`] is held rather than exposed so it lives for as long as the
/// fixture value does; dropping it would delete the directory that
/// [`Self::root`] points into. Bind the whole fixture — destructuring with
/// `..` drops the guard at the end of the `let` statement and deletes the root
/// before the test body runs.
///
/// Keeping the root canonical matters because
/// `load_config_file` canonicalizes paths before reading them, so tests that
/// speak in `Dir`-relative names still observe absolute, symlink-resolved
/// paths in errors and merge results.
pub(super) struct TestRoot {
    _temp: TempDir,
    /// Canonical form of the temporary root.
    pub(super) root: PathBuf,
    /// Directory capability scoped to the temporary root, for fixture writes.
    pub(super) dir: Dir,
}

/// Fallible fixture returning a fresh isolation root for one test.
///
/// Consume it as `test_root: Result<TestRoot>` and bind the whole value
/// (`let root = test_root?;`) so the [`TempDir`] guard is not dropped early.
/// Renaming the binding also keeps the denied `shadow_*` lints satisfied.
#[fixture]
pub(super) fn test_root() -> Result<TestRoot> {
    let temp = TempDir::new().context("create isolated configuration directory")?;
    let dir = Dir::open_ambient_dir(temp.path(), ambient_authority())
        .context("open isolated configuration directory")?;
    let root = to_anyhow(canonicalise(temp.path()))?;
    Ok(TestRoot {
        _temp: temp,
        root,
        dir,
    })
}

/// Run `f` against a fresh isolation root.
///
/// The callback receives, in order, the root's [`Dir`], the canonical root,
/// and the `config.toml` path inside it. The loader now creates its own
/// cycle-detection state per call, so the fixture no longer hands any in: a
/// test cannot accidentally share traversal state between loads.
pub(super) fn with_fresh_root<F>(f: F) -> Result<()>
where
    F: FnOnce(&Dir, &Path, &Path) -> Result<()>,
{
    let test_root = test_root()?;
    let current = test_root.root.join("config.toml");
    f(&test_root.dir, &test_root.root, &current)
}

/// Bridge the crate's typed error into the suite's `anyhow::Result`.
///
/// The file-module tests assert on context and source chains, so they run on
/// `anyhow`; this adapts production helpers without discarding the typed
/// [`crate::OrthoError`] that those assertions inspect.
pub(super) fn to_anyhow<T>(result: crate::OrthoResult<T>) -> Result<T> {
    result.map_err(anyhow::Error::new)
}

pub(super) fn assert_normalize_cycle_key(
    windows_input: &str,
    windows_expected: &str,
    unix_input: &str,
    unix_expected: &str,
) -> Result<()> {
    let (input, expected) = if cfg!(windows) {
        (
            PathBuf::from(windows_input),
            PathBuf::from(windows_expected),
        )
    } else {
        (PathBuf::from(unix_input), PathBuf::from(unix_expected))
    };
    anyhow::ensure!(
        normalize_cycle_key(&input) == expected,
        "normalised path mismatch for input {input:?}"
    );
    Ok(())
}

#[derive(Debug)]
struct InnerError;

impl std::fmt::Display for InnerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "inner error")
    }
}

impl std::error::Error for InnerError {}

#[derive(Debug)]
struct OuterError {
    source: InnerError,
}

impl std::fmt::Display for OuterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "outer error")
    }
}

impl std::error::Error for OuterError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

fn sample_file_error(path: &str) -> Arc<crate::OrthoError> {
    Arc::new(crate::OrthoError::File {
        path: PathBuf::from(path),
        source: Box::new(OuterError { source: InnerError }),
    })
}

/// Assert the canonicalization context survives onto the typed error.
///
/// A bare `?` on the canonicalizer would still fail, but would drop the
/// "canonicalise configuration root directory" context that tells a caller
/// which step failed. This guards that context, and the underlying
/// `OrthoError::File` chain beneath it, against a refactor that flattens it.
#[test]
fn canonical_root_and_current_preserves_error_chain() -> Result<()> {
    let err =
        canonical_root_and_current_with(Path::new("."), |_| Err(sample_file_error("config.toml")))
            .expect_err("expected canonical_root_and_current to fail");
    let chain: Vec<String> = err.chain().map(ToString::to_string).collect();
    anyhow::ensure!(
        chain
            .iter()
            .any(|message| message.contains("canonicalise configuration root directory")),
        "expected context message in error chain, got {chain:?}"
    );
    anyhow::ensure!(
        chain.iter().any(|message| message == "outer error"),
        "expected outer error in chain, got {chain:?}"
    );
    anyhow::ensure!(
        chain.iter().any(|message| message.contains("config.toml")),
        "expected file path context in chain, got {chain:?}"
    );
    anyhow::ensure!(
        chain.iter().any(|message| message == "inner error"),
        "expected inner error in chain, got {chain:?}"
    );
    Ok(())
}

#[test]
fn to_anyhow_preserves_error_chain() -> Result<()> {
    let err = to_anyhow::<()>(Err(sample_file_error("config.toml")))
        .expect_err("expected to_anyhow to fail");
    let chain: Vec<String> = err.chain().map(ToString::to_string).collect();
    anyhow::ensure!(
        chain.iter().any(|message| message == "outer error"),
        "expected outer error in chain, got {chain:?}"
    );
    anyhow::ensure!(
        chain.iter().any(|message| message == "inner error"),
        "expected inner error in chain, got {chain:?}"
    );
    Ok(())
}

/// A selected symlink pointing outside its own directory is still followed.
///
/// The loader canonicalises before opening the target's parent through a
/// capability handle. Checking the link itself inside the link's directory
/// would reject these targets even though they are readable regular files:
/// one link is absolute, the other climbs out with `..`.
#[cfg(unix)]
#[test]
fn selected_symlinks_outside_their_directory_are_followed() -> Result<()> {
    let root = TempDir::new().context("create the fixture root")?;
    let target_dir = root.path().join("target");
    let link_dir = root.path().join("links");
    std::fs::create_dir_all(&target_dir).context("create the target directory")?;
    std::fs::create_dir_all(&link_dir).context("create the link directory")?;
    let target = target_dir.join("target.toml");
    std::fs::write(&target, "value = 1\n").context("write the target configuration")?;

    let absolute = link_dir.join("absolute.toml");
    std::os::unix::fs::symlink(&target, &absolute).context("create the absolute symlink")?;
    let relative = link_dir.join("relative.toml");
    std::os::unix::fs::symlink("../target/target.toml", &relative)
        .context("create the parent-relative symlink")?;

    for link in [&absolute, &relative] {
        let figment = to_anyhow(crate::load_config_file(link))?
            .ok_or_else(|| anyhow!("expected {} to load", link.display()))?;
        let value: serde_json::Value = figment
            .extract()
            .with_context(|| format!("extract the value from {}", link.display()))?;
        anyhow::ensure!(
            value.get("value") == Some(&serde_json::json!(1)),
            "expected the target's value through {}, got {value}",
            link.display()
        );

        // Composition takes the same existence check, then reads the chain.
        let outcome = crate::ConfigDiscovery::builder("demo")
            .clear_project_roots()
            .add_required_path(link)
            .env_source(Arc::new(crate::MapEnv::new()))
            .build()
            .compose_layers();
        anyhow::ensure!(
            outcome.required_errors.is_empty() && outcome.value.len() == 1,
            "composition should follow {} to one layer, got {} layer(s): {:?}",
            link.display(),
            outcome.value.len(),
            outcome.required_errors
        );
        let layer = outcome
            .value
            .first()
            .ok_or_else(|| anyhow!("expected a composed layer for {}", link.display()))?;
        anyhow::ensure!(
            layer.value().get("value") == Some(&serde_json::json!(1)),
            "expected the target's value through composition of {}, got {}",
            link.display(),
            layer.value()
        );
    }
    Ok(())
}

#[cfg(not(feature = "toml"))]
#[rstest::rstest]
#[case("disabled.toml")]
#[case("fallback.conf")]
fn disabled_toml_reports_the_required_format(
    test_root: anyhow::Result<TestRoot>,
    #[case] file: &str,
) -> anyhow::Result<()> {
    let root = test_root?;
    root.dir.write(file, b"port = 80")?;
    let error = crate::load_config_file(&root.root.join(file))
        .expect_err("TOML must be unavailable without its feature");
    anyhow::ensure!(
        error.to_string().contains("toml feature disabled"),
        "unexpected refusal {error}"
    );
    Ok(())
}
