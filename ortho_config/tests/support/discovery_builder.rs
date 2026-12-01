//! The discovery instance the injected-source suites are all built around.
//!
//! Four suites — candidates, properties, telemetry and metrics — each need a
//! `ConfigDiscovery` configured identically: the same application name, the
//! same selector variable, the platform project roots cleared, one
//! deterministic project root in their place, and one pinned working
//! directory. Four copies of that builder drift independently, and a suite
//! quietly testing a differently-configured discovery is a suite whose
//! disagreement with the others means nothing.
//!
//! Sharing this does not weaken the isolation those suites document. The
//! helper is a pure builder: it holds no state, mutates nothing, and touches
//! neither the process environment nor the filesystem. Each call returns a
//! fresh `ConfigDiscovery` over the caller's own [`MapEnv`], so cases remain
//! independent and free to run concurrently.

use ortho_config::{ConfigDiscovery, MapEnv};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The application name used across the injected-discovery suites.
pub const APP: &str = "demo";
/// The selector variable name used across the injected-discovery suites.
pub const SELECTOR: &str = "DEMO_CONFIG";
/// The single deterministic project root used across the suites.
pub const PROJECT_ROOT: &str = "/workspace";

/// The working directory every injected-discovery source reports.
///
/// Fully qualified on Windows on purpose. A drive-less rooted expectation such
/// as `/users/injected` takes its drive from this directory, so a bare
/// `/workspace` would leave the drive to the runner's process and make the
/// Windows cases depend on the machine.
#[cfg(windows)]
pub const WORKING_DIR: &str = r"C:\workspace";

/// The working directory every injected-discovery source reports.
#[cfg(not(windows))]
pub const WORKING_DIR: &str = "/workspace";

/// Build a discovery reading `env` and nothing else the host provides.
///
/// `clear_project_roots` is what makes the result deterministic: without it the
/// discovered roots depend on the working directory of whichever process ran
/// the test. The returned `ConfigDiscovery` reads only the supplied `MapEnv`
/// — never the process environment — resolves its sole project root to
/// `/workspace` (the [`PROJECT_ROOT`] constant), and reports [`WORKING_DIR`]
/// as the working directory that anchors incomplete paths.
///
/// # Examples
///
/// ```rust
/// use ortho_config::MapEnv;
///
/// #[path = "support/discovery_builder.rs"]
/// mod discovery_builder;
///
/// use discovery_builder::{PROJECT_ROOT, SELECTOR, WORKING_DIR, discovery_with};
///
/// // A relative selector is anchored to the pinned working directory.
/// let env = MapEnv::new().with_var(SELECTOR, "demo/config.toml");
/// let candidates = discovery_with(env).candidates();
///
/// assert_eq!(
///     candidates[0],
///     std::path::Path::new(WORKING_DIR).join("demo/config.toml")
/// );
/// // The sole project root is `PROJECT_ROOT`, not the caller's directory,
/// // and contributes its dotfile to the tail of the list.
/// assert!(candidates.contains(&std::path::PathBuf::from(PROJECT_ROOT).join(".demo.toml")));
/// ```
#[must_use]
pub fn discovery_with(env: MapEnv) -> ConfigDiscovery {
    discovery_in(env, WORKING_DIR)
}

/// Build a discovery whose source reports `working_dir`.
///
/// The Windows path-shape cases pin other directories — another drive, a UNC
/// share, a verbatim path, or a relative directory — so the anchoring rule can
/// be observed for each shape of injected prefix.
#[must_use]
pub fn discovery_in(env: MapEnv, working_dir: impl Into<PathBuf>) -> ConfigDiscovery {
    ConfigDiscovery::builder(APP)
        .env_var(SELECTOR)
        .clear_project_roots()
        .add_project_root(Path::new(PROJECT_ROOT))
        .env_source(Arc::new(env.with_current_dir(working_dir)))
        .build()
}
