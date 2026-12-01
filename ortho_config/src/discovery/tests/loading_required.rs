//! Regressions for required-candidate traversal and selector anchoring.
//!
//! These cases complement `loading.rs` without pushing it past the
//! repository's 400-line file cap. They exercise fail-closed properties that a
//! first-success walk can otherwise hide: a required candidate after the first
//! success, a relative selector the environment source cannot anchor, an empty
//! required path, a selected path that is not valid Unicode, and the deferred
//! parse of a malformed JSON5 or YAML file.

#[cfg(any(feature = "json5", feature = "yaml"))]
use std::path::Path;
use std::sync::Arc;

use anyhow::{Result, anyhow, ensure};
use camino::Utf8PathBuf;
use rstest::rstest;
use tempfile::TempDir;

use super::super::fixtures::{config_temp_dir, sample_config_file};
#[cfg(not(feature = "json5"))]
use super::{RequiredCase, run_required_failure_case};
use super::{expect_file_error, open_cap_utf8_dir, write_cap_file};
use crate::MapEnv;
use crate::discovery::ConfigDiscovery;

/// A source holding fixture variables but unable to report a working directory.
#[derive(Debug)]
struct NoWorkingDirectory(MapEnv);

impl crate::EnvSource for NoWorkingDirectory {
    fn get(&self, key: &str) -> Option<std::ffi::OsString> {
        crate::EnvSource::get(&self.0, key)
    }

    fn current_dir(&self) -> std::io::Result<std::path::PathBuf> {
        Err(std::io::Error::other("deleted"))
    }
}

/// A required candidate after the first success is still checked.
///
/// Both paths are required and precede every optional candidate, so the first
/// load is the first required path. The walk must still attempt the second
/// required path; otherwise its absence is hidden by the first success.
#[rstest]
fn load_first_checks_required_candidates_after_a_success(
    config_temp_dir: Result<TempDir>,
) -> Result<()> {
    let temp_dir = config_temp_dir?;
    let dir_path = temp_dir.path();
    let first = dir_path.join("first.toml");
    let missing = dir_path.join("second-missing.toml");
    let dir = open_cap_utf8_dir(dir_path)?;
    write_cap_file(&dir, "first.toml", "is_enabled = true")?;

    let discovery = ConfigDiscovery::builder("hello_world")
        .env_source(Arc::new(MapEnv::new()))
        .add_required_path(&first)
        .add_required_path(&missing)
        .build();

    let outcome = discovery.load_first_partitioned();
    ensure!(
        outcome.figment.is_some(),
        "expected the first required candidate to load"
    );
    ensure!(
        outcome.required_errors.len() == 1,
        "expected the missing second required path, got {} error(s)",
        outcome.required_errors.len()
    );
    expect_file_error(discovery.load_first(), "second-missing.toml")
}

/// A relative selector that cannot be anchored fails closed.
///
/// The automatic XDG candidate would load, so the only reason for the failure
/// is the selector's required resolution error. Resolving the path against the
/// process working directory instead would be the boundary violation
/// `ConfigDiscovery` exists to prevent.
#[rstest]
fn load_first_fails_when_relative_selector_cannot_be_anchored(
    sample_config_file: Result<(TempDir, Utf8PathBuf)>,
) -> Result<()> {
    let (temp_dir, _config_path) = sample_config_file?;
    let source = NoWorkingDirectory(
        MapEnv::new()
            .with_var("XDG_CONFIG_HOME", temp_dir.path())
            .with_var("HELLO_WORLD_CONFIG_PATH", "chosen.toml"),
    );
    let discovery = ConfigDiscovery::builder("hello_world")
        .env_var("HELLO_WORLD_CONFIG_PATH")
        .env_source(Arc::new(source))
        .build();

    let outcome = discovery.load_first_partitioned();
    ensure!(
        outcome.figment.is_some(),
        "expected the automatic candidate to load"
    );
    ensure!(
        !outcome.required_errors.is_empty(),
        "expected the unanchorable selector to be a required error"
    );
    expect_file_error(discovery.load_first(), "chosen.toml")
}

/// An empty required path is a failure, not a silently ignored candidate.
///
/// `add_required_path("")` names no file. Dropping it quietly would leave the
/// caller holding a successful fallback and no signal that the path they made
/// mandatory was unusable — the same silent fallback this contract exists to
/// prevent. An empty *selector* value is a different rule and still selects
/// nothing; [`super::loading`] pins that half.
#[rstest]
fn load_first_fails_when_a_required_path_is_empty(config_temp_dir: Result<TempDir>) -> Result<()> {
    let temp_dir = config_temp_dir?;
    let valid = temp_dir.path().join("valid.toml");
    let dir = open_cap_utf8_dir(temp_dir.path())?;
    write_cap_file(&dir, "valid.toml", "is_enabled = true")?;

    let discovery = ConfigDiscovery::builder("hello_world")
        .env_source(Arc::new(MapEnv::new()))
        .add_required_path("")
        .add_explicit_path(&valid)
        .build();

    let outcome = discovery.load_first_partitioned();
    ensure!(
        outcome.figment.is_some(),
        "the optional fallback should still load"
    );
    ensure!(
        outcome.required_errors.len() == 1,
        "the empty required path should be one required error, got {}",
        outcome.required_errors.len()
    );
    match discovery.load_first() {
        Ok(_) => Err(anyhow!(
            "an empty required path must not be satisfied by a fallback"
        )),
        Err(error) => {
            ensure!(
                matches!(
                    &*error,
                    crate::OrthoError::File { path, .. } if path.as_os_str().is_empty()
                ),
                "expected a file error naming the empty required path, got {error:?}"
            );
            Ok(())
        }
    }
}

/// A missing selector fails closed before a later **automatic** candidate.
///
/// The public builder's fail-closed cases elsewhere pair a failing selector
/// with an `add_explicit_path` fallback, and explicit paths are generated
/// *before* the selector. This case puts the fallback where the issue's
/// scenario puts it: an automatic platform candidate generated after the
/// selector. A first-success walk would return the automatic file and never
/// look at the selector again, so only the required-after-success rule makes
/// this fail.
#[rstest]
fn load_first_fails_for_a_missing_selector_before_an_automatic_candidate(
    sample_config_file: Result<(TempDir, Utf8PathBuf)>,
) -> Result<()> {
    let (temp_dir, _config_path) = sample_config_file?;
    let missing = temp_dir.path().join("missing.toml");
    let env = MapEnv::new()
        .with_var("XDG_CONFIG_HOME", temp_dir.path())
        .with_var("XDG_CONFIG_DIRS", temp_dir.path().join("no-xdg-dirs"))
        .with_var("HELLO_WORLD_CONFIG_PATH", &missing);
    let discovery = ConfigDiscovery::builder("hello_world")
        .env_var("HELLO_WORLD_CONFIG_PATH")
        .env_source(Arc::new(env))
        .build();

    let outcome = discovery.load_first_partitioned();
    ensure!(
        outcome.figment.is_some(),
        "expected the automatic platform candidate to load"
    );
    ensure!(
        outcome.required_errors.len() == 1,
        "the missing selector should be one required error, got {}",
        outcome.required_errors.len()
    );
    expect_file_error(discovery.load_first(), "missing.toml")
}

/// Assert that a malformed later required selector of a deferred format fails.
///
/// JSON5 and YAML providers defer parse errors until the Figment is queried.
/// `load_config_file` performs an `extends` lookup before returning, and that
/// lookup forces the deferred parse into a file error, so the malformed
/// selector is a required failure even though the optional TOML fallback is
/// generated first and loads successfully.
#[cfg(any(feature = "json5", feature = "yaml"))]
fn assert_deferred_selector_failure(dir_path: &Path, file_name: &str) -> Result<()> {
    let selected = dir_path.join(file_name);
    let valid = dir_path.join("valid.toml");
    let discovery = ConfigDiscovery::builder("hello_world")
        .env_var("HELLO_WORLD_CONFIG_PATH")
        .env_source(Arc::new(
            MapEnv::new().with_var("HELLO_WORLD_CONFIG_PATH", &selected),
        ))
        .add_explicit_path(valid)
        .build();

    let outcome = discovery.load_first_partitioned();
    ensure!(
        outcome.figment.is_some(),
        "expected the optional fallback to load"
    );
    ensure!(
        !outcome.required_errors.is_empty(),
        "expected the malformed selector to be a required error"
    );
    expect_file_error(discovery.load_first(), file_name)
}

/// A selector naming a file in a format disabled at build time fails closed.
#[cfg(not(feature = "json5"))]
#[rstest]
fn load_first_fails_when_selector_format_is_disabled(
    config_temp_dir: Result<TempDir>,
) -> Result<()> {
    run_required_failure_case(
        config_temp_dir,
        RequiredCase {
            selected_name: "selected.json5",
            selected_contents: Some("{ is_enabled: true }"),
            required_explicit: false,
            error_name: "selected.json5",
        },
    )
}

/// A malformed JSON5 selector is reported even when an earlier file loaded.
#[cfg(feature = "json5")]
#[rstest]
fn load_first_fails_when_later_required_json5_selector_is_malformed(
    config_temp_dir: Result<TempDir>,
) -> Result<()> {
    let temp_dir = config_temp_dir?;
    let dir = open_cap_utf8_dir(temp_dir.path())?;
    write_cap_file(&dir, "broken.json5", "{ is_enabled: ")?;
    write_cap_file(&dir, "valid.toml", "is_enabled = false")?;
    assert_deferred_selector_failure(temp_dir.path(), "broken.json5")
}

/// A malformed YAML selector is reported even when an earlier file loaded.
#[cfg(feature = "yaml")]
#[rstest]
fn load_first_fails_when_later_required_yaml_selector_is_malformed(
    config_temp_dir: Result<TempDir>,
) -> Result<()> {
    let temp_dir = config_temp_dir?;
    let dir = open_cap_utf8_dir(temp_dir.path())?;
    write_cap_file(&dir, "broken.yaml", "is_enabled: [")?;
    write_cap_file(&dir, "valid.toml", "is_enabled = false")?;
    assert_deferred_selector_failure(temp_dir.path(), "broken.yaml")
}

/// A selected path that is not valid Unicode is read as the caller spelled it.
///
/// The loader used to convert the path to UTF-8 before touching the
/// filesystem, replacing invalid bytes with U+FFFD. That lossy spelling names
/// a *different* file, so a selection of `bad\xff.toml` could be answered by a
/// readable `bad\u{fffd}.toml` sitting beside it — the required file would be
/// missing, yet discovery would load a value and never report the failure.
///
/// Both files exist here and the replacement-character one is valid, so only a
/// native read can produce the required error. The decode marker in the valid
/// file proves which file a regressed loader would have read.
#[cfg(unix)]
#[rstest]
fn load_first_reads_a_non_utf8_selected_path_natively(
    config_temp_dir: Result<TempDir>,
) -> Result<()> {
    // Imported here, not at module scope: on Windows this test is compiled out
    // and a module-level import would then be unused under `-D warnings`.
    use anyhow::Context as _;
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;

    let temp_dir = config_temp_dir?;
    let dir_path = temp_dir.path();
    let selected = dir_path.join(OsStr::from_bytes(b"bad\xff.toml"));
    let decoded = dir_path.join("bad\u{fffd}.toml");
    let valid = dir_path.join("valid.toml");

    std::fs::write(&decoded, "decoded = true")
        .context("write the replacement-character fixture")?;
    std::fs::write(&selected, "{ not valid toml = =")
        .context("write the non-UTF-8 selected fixture")?;
    std::fs::write(&valid, "is_enabled = true").context("write the valid fallback")?;

    let discovery = ConfigDiscovery::builder("hello_world")
        .env_var("HELLO_WORLD_CONFIG_PATH")
        .env_source(Arc::new(
            MapEnv::new().with_var("HELLO_WORLD_CONFIG_PATH", &selected),
        ))
        .add_explicit_path(&valid)
        .build();

    let outcome = discovery.load_first_partitioned();
    ensure!(
        outcome.figment.is_some(),
        "the optional TOML fallback should still load"
    );
    ensure!(
        outcome.required_errors.len() == 1,
        "the selected file must be attempted once and fail once, got {} error(s)",
        outcome.required_errors.len()
    );
    match discovery.load_first() {
        Ok(_) => Err(anyhow!(
            "a lossy read would have loaded bad\u{fffd}.toml as the selected file"
        )),
        Err(error) => {
            // The selected name is not valid Unicode, so it cannot be compared
            // as a `&str`. Compare the native bytes of the final component:
            // a lossy round trip would name the replacement-character file,
            // and that is the file that holds valid contents.
            let selected_name = selected
                .file_name()
                .ok_or_else(|| anyhow!("the selected fixture has no file name"))?;
            ensure!(
                names_native_file_error(error.as_ref(), selected_name.as_bytes()),
                "the error must name the selected path, not a lossy spelling: {error:?}"
            );
            Ok(())
        }
    }
}

/// Returns true when `error` names a file whose native bytes are `expected`.
#[cfg(unix)]
fn names_native_file_error(error: &crate::OrthoError, expected: &[u8]) -> bool {
    use std::os::unix::ffi::OsStrExt as _;

    match error {
        crate::OrthoError::File { path, .. } => path
            .file_name()
            .is_some_and(|name| name.as_bytes() == expected),
        crate::OrthoError::Aggregate(aggregated) => aggregated
            .iter()
            .any(|inner| names_native_file_error(inner, expected)),
        _ => false,
    }
}
