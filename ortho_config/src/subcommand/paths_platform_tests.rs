//! Unit tests for subcommand path resolution on non-Unix targets.
//!
//! These cases cover the named home variables and the source-supplied platform
//! fallbacks that only non-Unix discovery consults. The Unix ladder, its XDG
//! resolution and first-existing selection live in the sibling `tests`,
//! `probe_tests`, `proptests` and `xdg_tests` modules.
//!
//! Only [`Path::is_absolute`] counts as a usable directory here: this resolver
//! has no working directory to anchor an incomplete path to, so a drive-less
//! rooted or drive-relative Windows value is refused and the next rung of the
//! ladder is consulted.

use super::*;
use crate::{EnvSource, MapEnv};
use anyhow::{Result, ensure};
use std::ffi::OsString;
use std::path::PathBuf;

/// A named source that also supplies an injected platform configuration root.
///
/// Used by the non-Unix cases, where discovery consults
/// `config_dir_fallback` after the named home variables.
#[derive(Debug)]
struct PlatformFallbackEnv {
    vars: MapEnv,
    config_dir: Option<PathBuf>,
}

impl EnvSource for PlatformFallbackEnv {
    /// Resolve `key` from the captured map.
    fn get(&self, key: &str) -> Option<OsString> {
        self.vars.get(key)
    }

    /// Return the injected platform root, or `None` to model an unavailable one.
    fn config_dir_fallback(&self) -> Option<PathBuf> {
        self.config_dir.clone()
    }
}

/// A named source that supplies both platform fallbacks.
///
/// The home fallback is what `ProcessEnv` would take from the user database,
/// so a case using this type never depends on the machine it runs on. Gated to
/// Windows because only the Windows fallback cases use it; on another non-Unix
/// target it would be dead code.
#[derive(Debug)]
struct PlatformFallbacksEnv {
    vars: MapEnv,
    home: Option<PathBuf>,
    config_dir: Option<PathBuf>,
}

impl EnvSource for PlatformFallbacksEnv {
    /// Resolve `key` from the captured map.
    fn get(&self, key: &str) -> Option<OsString> {
        self.vars.get(key)
    }

    /// Return the injected home fallback, or `None` to model an unavailable
    /// user database.
    fn home_fallback(&self) -> Option<PathBuf> {
        self.home.clone()
    }

    /// Return the injected platform root, or `None` to model an unavailable one.
    fn config_dir_fallback(&self) -> Option<PathBuf> {
        self.config_dir.clone()
    }
}

/// Expand one stem into the candidate list `push_stem_candidates` would build.
fn extension_paths(dir: &std::path::Path, stem: &str) -> Vec<PathBuf> {
    EXT_GROUPS
        .iter()
        .flat_map(|group| *group)
        .map(|extension| dir.join(format!("{stem}.{extension}")))
        .collect()
}

/// The expected list for a home group, an optional platform root, and the base.
fn platform_expectation(
    home: &std::path::Path,
    config_root: Option<&std::path::Path>,
    base: &std::path::Path,
) -> Vec<PathBuf> {
    let mut expected = extension_paths(home, ".app");
    if let Some(root) = config_root {
        expected.extend(extension_paths(&root.join("app"), "config"));
    }
    expected.extend(extension_paths(base, ".app"));
    expected
}

/// An injected platform root follows home candidates and precedes the local base.
#[test]
fn injected_platform_config_root_preserves_candidate_order() -> Result<()> {
    let home = PathBuf::from("C:/injected/home");
    let config_root = PathBuf::from("C:/injected/config");
    let base = PathBuf::from("C:/injected/base");
    let source = PlatformFallbackEnv {
        vars: MapEnv::new().with_var("HOME", &home),
        config_dir: Some(config_root.clone()),
    };
    let prefix = Prefix::new("app");
    let paths = candidate_paths_at(&prefix, &base, &source)?;
    ensure!(
        paths == platform_expectation(&home, Some(&config_root), &base),
        "platform candidate order differs: {paths:?}"
    );
    Ok(())
}

/// A closed map source never reads the host platform configuration directory.
#[test]
fn map_env_omits_ambient_platform_config_root() {
    let base = PathBuf::from("C:/injected/base");
    let paths = candidate_paths_at(&Prefix::new("app"), &base, &MapEnv::new())
        .expect("closed map candidates resolve");
    assert_eq!(
        paths,
        extension_paths(&base, ".app"),
        "a closed map must contribute only the local base"
    );
}

/// A relative platform configuration directory is refused.
#[test]
fn relative_platform_config_root_yields_no_process_relative_candidate() -> Result<()> {
    let base = PathBuf::from("C:/injected/base");
    let source = PlatformFallbackEnv {
        vars: MapEnv::new(),
        config_dir: Some(PathBuf::from("relative-config")),
    };

    let paths = candidate_paths_at(&Prefix::new("app"), &base, &source)?;

    ensure!(
        paths.iter().all(|path| path.is_absolute()),
        "a process-relative candidate leaked: {paths:?}"
    );
    Ok(())
}

/// An incomplete `HOME` names no stable directory, so `USERPROFILE` supplies
/// the home instead.
///
/// Both shapes are Windows-only: `\injected\home` is drive-less rooted, so it
/// would land on whichever drive the process has current, and `C:injected\home`
/// is drive-relative, so it would land on that drive's own current directory.
/// Neither can be honoured without a working directory, which this resolver
/// does not have. Gated on `not(any(unix, redox))` rather than `windows`
/// because this module is compiled only for those targets, so a narrower gate
/// would leave nothing here and its imports unused.
#[cfg(not(any(unix, target_os = "redox")))]
#[rstest::rstest]
#[case::drive_less_rooted(r"\injected\home")]
#[case::drive_relative(r"C:injected\home")]
fn incomplete_home_falls_through_to_userprofile(#[case] home: &str) -> Result<()> {
    let userprofile = PathBuf::from(r"C:\injected\userprofile");
    let base = PathBuf::from("C:/injected/base");
    let source = PlatformFallbackEnv {
        vars: MapEnv::new()
            .with_var("HOME", home)
            .with_var("USERPROFILE", &userprofile),
        config_dir: None,
    };

    let paths = candidate_paths_at(&Prefix::new("app"), &base, &source)?;

    ensure!(
        paths == platform_expectation(&userprofile, None, &base),
        "an incomplete HOME must fall through to USERPROFILE: {paths:?}"
    );
    Ok(())
}

/// Fully qualified `HOME` values are accepted, whatever their prefix shape.
#[cfg(not(any(unix, target_os = "redox")))]
#[rstest::rstest]
#[case::drive(r"D:\injected\home")]
#[case::unc(r"\\server\share\home")]
#[case::verbatim(r"\\?\C:\injected\home")]
fn fully_qualified_home_is_accepted(#[case] home: &str) -> Result<()> {
    let userprofile = PathBuf::from(r"C:\injected\userprofile");
    let base = PathBuf::from("C:/injected/base");
    let source = PlatformFallbackEnv {
        vars: MapEnv::new()
            .with_var("HOME", home)
            .with_var("USERPROFILE", &userprofile),
        config_dir: None,
    };

    let paths = candidate_paths_at(&Prefix::new("app"), &base, &source)?;

    ensure!(
        paths == platform_expectation(std::path::Path::new(home), None, &base),
        "a fully qualified HOME must be used as written: {paths:?}"
    );
    Ok(())
}

/// Incomplete fallbacks are omitted rather than probed through process state.
///
/// The home fallback and the platform configuration root are both held to the
/// same rule as the named variables. Each case gives one fallback a drive-less
/// rooted value and the other a drive-relative one, so neither can contribute.
#[cfg(not(any(unix, target_os = "redox")))]
#[rstest::rstest]
#[case::rooted_home(r"\injected\home", r"C:injected\config")]
#[case::rooted_config(r"C:injected\home", r"\injected\config")]
fn incomplete_fallbacks_are_omitted(#[case] home: &str, #[case] config_dir: &str) -> Result<()> {
    let base = PathBuf::from("C:/injected/base");
    let source = PlatformFallbacksEnv {
        vars: MapEnv::new(),
        home: Some(PathBuf::from(home)),
        config_dir: Some(PathBuf::from(config_dir)),
    };

    let paths = candidate_paths_at(&Prefix::new("app"), &base, &source)?;

    ensure!(
        paths == extension_paths(&base, ".app"),
        "incomplete fallbacks must contribute nothing: {paths:?}"
    );
    Ok(())
}
