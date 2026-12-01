//! Windows path shapes in a working directory injected on the environment
//! source.
//!
//! Derived discovery anchors an environment-named path to the source's own
//! working directory (see `discovery/candidates/anchor.rs`). On Windows three
//! shapes reach that rule, and each resolves differently:
//!
//! - **Fully qualified** (`C:\x`, `\\server\share\x`, `\\?\C:\x`): used as
//!   written.
//! - **Drive-less rooted** (`\x`, `/x`): joined to the injected directory, so it
//!   takes that directory's drive, UNC share, or verbatim prefix.
//! - **Drive-relative** (`C:x`): dropped. Windows resolves it against that
//!   drive's own current directory, which is process state no injected value
//!   names, and `Path::join` would replace the base with it rather than anchor
//!   it.
//!
//! Every expectation is a literal, so the cases pin the rule independently of
//! the helper the Unix suites share. The file is `cfg(windows)` because these
//! shapes do not exist as such elsewhere: on Unix `/x` is simply absolute.

#![cfg(windows)]

use anyhow::{Context as _, Result, anyhow, ensure};
use cap_std::{ambient_authority, fs::Dir};
use ortho_config::{ConfigDiscovery, MapEnv};
use rstest::rstest;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

/// The application name the fixtures discover under.
///
/// Stated here rather than shared with `support/discovery_builder.rs`: that
/// helper is included by the suites that run on every platform, and its
/// presence here would leave dead code in the Windows build of this binary.
const APP: &str = "demo";

/// The selector variable the fixtures read.
const SELECTOR: &str = "DEMO_CONFIG";

/// The single deterministic project root.
const PROJECT_ROOT: &str = "/workspace";

/// The dotfile `ConfigDiscoveryBuilder` derives for [`APP`].
const DOTFILE: &str = ".demo.toml";

/// Candidates generated for one base directory, in the order discovery emits.
///
/// Mirrors `ConfigDiscovery::candidates_for_base` under the features this
/// suite is built with. Stated separately from the Unix suites' helper so the
/// Windows rule has an independent witness.
fn base_group(directory: &str) -> Vec<PathBuf> {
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
fn home_group(directory: &str) -> Vec<PathBuf> {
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
fn tail(appdata: &str, localappdata: &str, home: &str) -> Vec<PathBuf> {
    let mut expected = base_group(appdata);
    expected.extend(base_group(localappdata));
    expected.extend(home_group(home));
    expected.push(PathBuf::from(PROJECT_ROOT).join(DOTFILE));
    expected
}

/// A `MapEnv` naming the Windows base directories and a home.
fn env() -> MapEnv {
    MapEnv::new()
        .with_var("APPDATA", r"D:\appdata")
        .with_var("LOCALAPPDATA", r"D:\localappdata")
        .with_var("HOME", r"C:\home")
}

/// Discover from `env`, pinned to `working_dir`.
fn candidates_in(env: MapEnv, working_dir: &str) -> Vec<PathBuf> {
    ConfigDiscovery::builder(APP)
        .env_var(SELECTOR)
        .clear_project_roots()
        .add_project_root(Path::new(PROJECT_ROOT))
        .env_source(Arc::new(env.with_current_dir(working_dir)))
        .build()
        .candidates()
}

/// The expected list for a selector case: the selector, then the shared tail.
fn with_selector(selector: &str) -> Vec<PathBuf> {
    let mut expected = vec![PathBuf::from(selector)];
    expected.extend(tail(r"D:\appdata", r"D:\localappdata", r"C:\home"));
    expected
}

/// A drive-less rooted selector takes the injected directory's drive.
#[rstest]
#[case::drive(r"C:\workspace", r"\chosen.toml", r"C:\chosen.toml")]
#[case::other_drive(r"D:\injected", r"\chosen.toml", r"D:\chosen.toml")]
#[case::slash_separator(r"C:\workspace", "/chosen.toml", r"C:\chosen.toml")]
#[case::nested(r"C:\workspace", r"\etc\chosen.toml", r"C:\etc\chosen.toml")]
fn drive_less_rooted_selector_takes_the_injected_drive(
    #[case] working_dir: &str,
    #[case] selector: &str,
    #[case] expected: &str,
) {
    let actual = candidates_in(env().with_var(SELECTOR, selector), working_dir);

    assert_eq!(
        actual,
        with_selector(expected),
        "a drive-less rooted selector must take the injected directory's drive"
    );
}

/// The injected directory's prefix is what a drive-less path inherits.
///
/// A UNC share and a verbatim path each carry a prefix, and joining keeps it —
/// which is what makes the drive-less case safe on those sources too.
#[rstest]
#[case::unc(
    r"\\server\share\workspace",
    r"\chosen.toml",
    r"\\server\share\chosen.toml"
)]
#[case::verbatim(r"\\?\C:\workspace", r"\chosen.toml", r"\\?\C:\chosen.toml")]
fn drive_less_rooted_selector_takes_the_injected_prefix(
    #[case] working_dir: &str,
    #[case] selector: &str,
    #[case] expected: &str,
) {
    let actual = candidates_in(env().with_var(SELECTOR, selector), working_dir);

    assert_eq!(
        actual.first().map(PathBuf::as_path),
        Some(Path::new(expected)),
        "a drive-less rooted selector must inherit the injected prefix, got {actual:?}"
    );
}

/// A fully qualified selector is used as written, whatever prefix it carries.
#[rstest]
#[case::drive(r"C:\chosen.toml")]
#[case::other_drive(r"E:\config\chosen.toml")]
#[case::unc(r"\\server\share\chosen.toml")]
#[case::verbatim(r"\\?\C:\chosen.toml")]
fn fully_qualified_selector_is_used_as_written(#[case] selector: &str) {
    let actual = candidates_in(env().with_var(SELECTOR, selector), r"C:\workspace");

    assert_eq!(
        actual,
        with_selector(selector),
        "a fully qualified selector must be used as written"
    );
}

/// A drive-relative selector is dropped rather than anchoring the process's
/// drive state into the load.
#[rstest]
#[case::same_drive(r"C:chosen.toml")]
#[case::other_drive(r"E:chosen.toml")]
#[case::nested(r"C:etc\chosen.toml")]
fn drive_relative_selector_is_dropped(#[case] selector: &str) {
    let actual = candidates_in(env().with_var(SELECTOR, selector), r"C:\workspace");

    assert_eq!(
        actual,
        tail(r"D:\appdata", r"D:\localappdata", r"C:\home"),
        "a drive-relative selector must contribute no candidate"
    );
}

/// A drive-less rooted `USERPROFILE` is anchored to the injected drive.
#[rstest]
#[case::same_drive(r"C:\workspace", r"\users\injected", r"C:\users\injected")]
#[case::other_drive(r"D:\injected", r"\users\injected", r"D:\users\injected")]
fn drive_less_rooted_userprofile_is_anchored(
    #[case] working_dir: &str,
    #[case] profile: &str,
    #[case] expected_home: &str,
) {
    let env = env().with_var("HOME", "").with_var("USERPROFILE", profile);
    let actual = candidates_in(env, working_dir);

    assert_eq!(
        actual,
        tail(r"D:\appdata", r"D:\localappdata", expected_home),
        "a drive-less rooted USERPROFILE must be anchored to the injected drive"
    );
}

/// A drive-relative home contributes no candidate, and the ladder does not
/// retry past it.
///
/// Derived discovery's home ladder resolves `HOME` before `USERPROFILE` and
/// does not revisit the choice when anchoring then fails, which is the rule it
/// already had for a relative value. So a drive-relative `HOME` leaves the
/// home rung empty even when a fully qualified `USERPROFILE` is also set. The
/// subcommand resolver, which re-checks each named value for usability, does
/// retry; the two are pinned separately.
///
/// A drive-relative `USERPROFILE` behaves the same way when `HOME` is unset,
/// and an empty `HOME` counts as unset so the anchored case above can reach it.
#[rstest]
#[case::drive_relative_home(r"C:home", r"C:\users\injected")]
#[case::drive_relative_userprofile("", r"C:users\injected")]
fn drive_relative_home_contributes_no_candidate(#[case] home: &str, #[case] profile: &str) {
    let env = env()
        .with_var("HOME", home)
        .with_var("USERPROFILE", profile);
    let actual = candidates_in(env, r"C:\workspace");

    let mut expected = base_group(r"D:\appdata");
    expected.extend(base_group(r"D:\localappdata"));
    expected.push(PathBuf::from(PROJECT_ROOT).join(DOTFILE));
    assert_eq!(
        actual, expected,
        "a drive-relative home must contribute nothing: {actual:?}"
    );
}

/// A drive-less rooted selector names the file that loads.
///
/// The candidate tests prove the selector is first in the list, not that
/// discovery opens it. Here the selector is rewritten as a drive-less path to a
/// real fixture: on the injected directory's drive it names the same file, so a
/// successful load is only possible if discovery anchored it there.
#[test]
fn a_drive_less_rooted_selector_loads_the_fixture() -> Result<()> {
    let dir = tempfile::tempdir().context("create the temporary directory")?;
    let path = write_fixture(dir.path(), "selected.toml")?;
    let drive_less = drop_prefix(&path)?;

    let discovery = ConfigDiscovery::builder(APP)
        .env_var(SELECTOR)
        .clear_project_roots()
        .add_project_root(std::path::Path::new(PROJECT_ROOT))
        .env_source(Arc::new(
            MapEnv::new()
                .with_var(SELECTOR, &drive_less)
                .with_current_dir(dir.path()),
        ))
        .build();

    // Anchoring restores the prefix `drop_prefix` removed, so the reported
    // candidate is the original fully qualified path, not the drive-less
    // spelling that named it. Path equality does not infer a missing drive.
    ensure!(
        discovery.candidates().first() == Some(&path),
        "the drive-less selector must resolve back to the fixture: {:?}",
        discovery.candidates()
    );
    let loaded = discovery
        .load_first()
        .context("discovery should not error")?
        .ok_or_else(|| anyhow!("the drive-less selector {drive_less:?} must load {path:?}"))?;
    ensure!(
        loaded.contains("recipient"),
        "the loaded figment must carry the fixture value"
    );
    Ok(())
}

/// A drive-relative selector falls back to the defaults instead of loading a
/// file relative to the process's per-drive directory.
///
/// `clear_project_roots` alone is not enough to empty the list: an empty root
/// list makes `build()` resolve the implicit project root from the source's
/// working directory, which would add `<dir>/.demo.toml`. The assertions below
/// would then be satisfied by that candidate rather than by the selector, so
/// the builder names one explicit root instead.
///
/// The root sits beneath the fixture directory and holds no file. A shared
/// root such as `/workspace` is drive-less rooted on Windows, so its candidate
/// would be resolved against whichever drive the runner has current; a real
/// `.demo.toml` there would load and fail the `is_none` assertion for a reason
/// that has nothing to do with the selector.
#[test]
fn a_drive_relative_selector_falls_back_to_the_defaults() -> Result<()> {
    let dir = tempfile::tempdir().context("create the temporary directory")?;
    let path = write_fixture(dir.path(), "selected.toml")?;
    let drive_relative = drive_relative_to(&path)?;
    let project_root = dir.path().join("project-root");

    let discovery = ConfigDiscovery::builder(APP)
        .env_var(SELECTOR)
        .clear_project_roots()
        .add_project_root(&project_root)
        .env_source(Arc::new(
            MapEnv::new()
                .with_var(SELECTOR, &drive_relative)
                .with_current_dir(dir.path()),
        ))
        .build();

    // The selector contributes nothing: the only candidate is the project
    // root's dotfile, and that path holds no file, so nothing loads.
    let candidates = discovery.candidates();
    ensure!(
        candidates == vec![project_root.join(DOTFILE)],
        "a drive-relative selector leaves only the project candidate, got {candidates:?}",
    );
    ensure!(
        discovery
            .load_first()
            .context("discovery should not error")?
            .is_none(),
        "a drive-relative selector must not load {drive_relative:?}"
    );
    Ok(())
}

/// Write `name` into `dir`, returning its full path.
///
/// The path is the temporary directory's own spelling, so a drive-less or
/// drive-relative rewrite of it names the same file on the same drive.
fn write_fixture(dir: &Path, name: &str) -> Result<PathBuf> {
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
fn drop_prefix(path: &Path) -> Result<PathBuf> {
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
fn drive_relative_to(path: &Path) -> Result<PathBuf> {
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
