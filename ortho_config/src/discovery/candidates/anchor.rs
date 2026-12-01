//! Anchoring of environment-named paths.
//!
//! A path an environment variable names (`XDG_CONFIG_HOME`, `HOME`, a config
//! path selector) may be relative. Left as it is, it resolves against the
//! *process* working directory when opened, which escapes a working directory
//! pinned on an injected source. Anchoring resolves it against the source's own
//! [`EnvSource::current_dir`](crate::EnvSource::current_dir) instead, so the
//! source stays the single authority on the ambient directory. For the process
//! source the two are the same directory, so nothing changes.
//!
//! Windows adds two shapes between "absolute" and "relative":
//!
//! - A *drive-less rooted* path such as `\config.toml` or `/users/x` names a
//!   location on whichever drive is current. [`Path::is_absolute`] is false and
//!   [`Path::has_root`] is true. Joining it to the source's directory keeps
//!   that directory's prefix — its drive, UNC share, or verbatim prefix — and
//!   so anchors it to the injected drive rather than the process's.
//! - A *drive-relative* path such as `C:config.toml` is resolved by Windows
//!   against that drive's own current directory, which is process state that no
//!   injected value can name. [`Path::join`](std::path::Path::join) replaces the
//!   base with such a path instead of anchoring it, so it is dropped.
//!
//! On Unix-likes a rooted path is absolute, so the first shape does not arise
//! there and only plain relative paths are anchored.

use std::path::{Component, Path, PathBuf};

use super::ConfigDiscovery;

impl ConfigDiscovery {
    /// Resolve `path` against the source's working directory unless it is
    /// already complete.
    ///
    /// A path is complete only when [`Path::is_absolute`] holds. Everything
    /// else follows the relative rule: a drive-less rooted Windows path takes
    /// the injected directory's prefix when joined, and a plain relative path
    /// is appended to it.
    ///
    /// Returns `None` for a path that cannot honour an injected working
    /// directory: a drive-relative Windows path, a drive-less rooted path when
    /// the working directory cannot supply a prefix, or any incomplete path
    /// when the source cannot report a working directory. Such a candidate
    /// could only be read relative to the process, which is exactly what an
    /// injected source must not allow.
    pub(super) fn anchored(&self, path: PathBuf) -> Option<PathBuf> {
        self.anchor(path).ok()
    }

    /// Resolve `path`, reporting why an incomplete path cannot be anchored.
    ///
    /// [`Self::anchored`] collapses the failure to `None` for callers that
    /// only need a usable candidate. The selector needs the reason: "the
    /// source has no working directory", "the source's directory has no
    /// prefix", and "the value is drive-relative" call for different
    /// diagnostics, and conflating them sends an operator to the wrong input.
    pub(super) fn anchor(&self, path: PathBuf) -> Result<PathBuf, AnchorFailure> {
        if path.is_absolute() {
            return Ok(path);
        }
        if is_drive_relative(&path) {
            return Err(AnchorFailure::DriveRelative);
        }
        let directory = self
            .env_source
            .current_dir()
            .map_err(|_| AnchorFailure::NoDirectory)?;
        let joined = directory.join(&path);
        // A drive-less rooted path takes the working directory's prefix, and
        // joining keeps that prefix only when the directory has one. If the
        // directory is itself drive-less (say `\workspace`), the result is
        // still drive-less and would resolve on the process's current drive,
        // so it is refused rather than silently escaping the injected source.
        if path.has_root() && !joined.is_absolute() {
            return Err(AnchorFailure::DirectoryWithoutPrefix);
        }
        Ok(joined)
    }
}

/// Why an incomplete path could not be anchored to the source.
#[derive(Clone, Copy)]
pub(super) enum AnchorFailure {
    /// The value is relative to a drive's own process directory.
    DriveRelative,
    /// The source could not report a working directory.
    NoDirectory,
    /// The source's directory has no drive or share prefix, so a rooted path
    /// would still depend on the process's current drive.
    DirectoryWithoutPrefix,
}

/// Report whether `path` names a location on a drive without saying where.
///
/// Windows parses `C:config.toml` as a [`Component::Prefix`] followed directly
/// by a normal component, with no root between them. Such a path is resolved
/// against the process's current directory *on that drive*, and `Path::join`
/// replaces the base with it rather than anchoring it. Prefixes occur only on
/// Windows, so the predicate is always false elsewhere.
pub(super) fn is_drive_relative(path: &Path) -> bool {
    !path.has_root() && matches!(path.components().next(), Some(Component::Prefix(_)))
}

#[cfg(test)]
mod tests {
    //! Unit tests for the path-shape classification.
    //!
    //! The Windows-specific assertions are `cfg(windows)`: `C:` is an ordinary
    //! directory name on Unix, so the shapes do not exist there. The Windows CI
    //! leg runs them, and the cross-target check compiles them.

    use std::sync::Arc;

    use super::*;
    use crate::MapEnv;

    /// A discovery whose source pins `directory` as its working directory.
    fn discovery_in(directory: &str) -> ConfigDiscovery {
        ConfigDiscovery::builder("demo")
            .clear_project_roots()
            .env_source(Arc::new(
                MapEnv::new().with_current_dir(PathBuf::from(directory)),
            ))
            .build()
    }

    /// A plain relative path has no prefix, so it is never drive-relative.
    #[test]
    fn a_plain_relative_path_is_not_drive_relative() {
        assert!(
            !is_drive_relative(Path::new("config.toml")),
            "a plain file name has no prefix component"
        );
        assert!(
            !is_drive_relative(Path::new("a/b/config.toml")),
            "a nested relative path has no prefix component"
        );
    }

    /// Only the drive-relative shape carries a prefix without a root.
    #[cfg(windows)]
    #[test]
    fn windows_shapes_are_classified_by_prefix_and_root() {
        assert!(
            is_drive_relative(Path::new(r"C:config.toml")),
            "a drive-relative path has a prefix and no root"
        );
        assert!(
            !is_drive_relative(Path::new(r"\config.toml")),
            "a drive-less rooted path has a root, so it is anchorable"
        );
        assert!(
            !is_drive_relative(Path::new(r"C:\config.toml")),
            "a fully qualified path is complete and never dropped"
        );
    }

    /// An absolute path is returned unchanged, so no directory is consulted.
    #[test]
    fn an_absolute_path_is_returned_unchanged() {
        let discovery = discovery_in("/workspace");

        #[cfg(windows)]
        let absolute = PathBuf::from(r"C:\etc\app.toml");
        #[cfg(not(windows))]
        let absolute = PathBuf::from("/etc/app.toml");

        assert_eq!(
            discovery.anchored(absolute.clone()),
            Some(absolute),
            "a complete path must be returned as written"
        );
    }

    /// A drive-less rooted path is refused when the directory cannot supply a
    /// prefix.
    ///
    /// Joining a rooted path keeps the base's prefix, and a drive-less
    /// directory has none, so the result would still resolve on the process's
    /// current drive. The candidate is dropped instead.
    #[cfg(windows)]
    #[test]
    fn a_drive_less_path_is_refused_without_a_directory_prefix() {
        let discovery = discovery_in(r"\workspace");

        assert_eq!(
            discovery.anchored(PathBuf::from(r"\config.toml")),
            None,
            "a drive-less directory must not leave the candidate drive-less"
        );
    }

    /// A drive-less rooted path takes the directory's prefix when it has one.
    #[cfg(windows)]
    #[test]
    fn a_drive_less_path_takes_the_directory_prefix() {
        let discovery = discovery_in(r"C:\workspace");

        assert_eq!(
            discovery.anchored(PathBuf::from(r"\config.toml")),
            Some(PathBuf::from(r"C:\config.toml")),
            "the candidate must inherit the injected directory's drive"
        );
    }

    /// A relative path is appended to the source's working directory.
    #[test]
    fn a_relative_path_is_joined_to_the_source_directory() {
        let discovery = discovery_in("/workspace");

        assert_eq!(
            discovery.anchored(PathBuf::from("app.toml")),
            Some(PathBuf::from("/workspace/app.toml")),
            "a relative path must be anchored to the source directory"
        );
    }
}
