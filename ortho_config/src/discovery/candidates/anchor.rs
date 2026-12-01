//! Anchoring of environment-named relative paths.
//!
//! A path an environment variable names (`XDG_CONFIG_HOME`, `HOME`, a config
//! path selector) may be relative. Left as it is, it resolves against the
//! *process* working directory when opened, which escapes a working directory
//! pinned on an injected source. Anchoring resolves it against the source's own
//! [`EnvSource::current_dir`](crate::EnvSource::current_dir) instead, so the
//! source stays the single authority on the ambient directory. For the process
//! source the two are the same directory, so nothing changes.

use std::path::PathBuf;

use super::ConfigDiscovery;

impl ConfigDiscovery {
    /// Resolve `path` against the source's working directory when it is relative.
    ///
    /// Returns `None` for a relative path when the source cannot report a
    /// working directory: such a candidate could only be read relative to the
    /// process, which is exactly what an injected source must not allow.
    ///
    /// On Windows two forms are easy to mistake for anchored paths, and both
    /// are handled here rather than being left to the filesystem:
    ///
    /// * `C:chosen.toml` has a drive prefix but no root. It is *drive-relative*
    ///   — Windows resolves it against that drive's process working directory —
    ///   and `PathBuf::join` would return it unchanged rather than combining it
    ///   with the source directory. The source cannot report another drive's
    ///   directory, so this fails closed.
    /// * `\chosen.toml` has a root but no prefix. It is not absolute, but
    ///   joining it keeps the source directory's prefix and replaces the rest,
    ///   yielding a location on the source directory's own drive or UNC share.
    ///   That is deterministic given the source, so it is anchored rather than
    ///   dropped.
    pub(super) fn anchored(&self, path: PathBuf) -> Option<PathBuf> {
        if path.is_absolute() {
            return Some(path);
        }
        #[cfg(windows)]
        if path
            .components()
            .next()
            .is_some_and(|component| matches!(component, std::path::Component::Prefix(_)))
        {
            return None;
        }
        self.env_source
            .current_dir()
            .ok()
            .map(|directory| directory.join(path))
    }
}
