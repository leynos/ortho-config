//! Regression coverage for required selectors in scoped composition.

use std::sync::Arc;

use anyhow::{Result, ensure};
use ortho_config::{AutomaticMode, ConfigDiscovery, DiscoveryScope, MapEnv};

/// A required selector with no automatic scope is reported by `StackScopes`.
///
/// `StackScopes` walks only automatic scopes, so an explicit selector would
/// otherwise be invisible to the composition: its missing file would produce no
/// error and the caller could silently fall back to the stacked files.
#[test]
fn stack_scopes_reports_a_missing_required_selector() -> Result<()> {
    let discovery = ConfigDiscovery::builder("demo")
        .clear_project_roots()
        .env_var("DEMO_CONFIG")
        .env_source(Arc::new(
            MapEnv::new().with_var("DEMO_CONFIG", "/nonexistent/selected.toml"),
        ))
        .build();

    let outcome =
        discovery.compose_scoped_layers(AutomaticMode::StackScopes, &[DiscoveryScope::User]);

    ensure!(
        outcome.value.is_empty(),
        "the missing selector should contribute no layers"
    );
    ensure!(
        outcome.required_errors.len() == 1,
        "the missing selector should be one required error, got {}",
        outcome.required_errors.len()
    );
    ensure!(
        outcome.optional_errors.is_empty(),
        "the missing selector should not be optional"
    );
    Ok(())
}

/// A required path shared by two scopes is reported once, not once per scope.
///
/// The selector names `$XDG_CONFIG_HOME/demo/config.toml`, which the user rung
/// generates too; setting the project root to `$XDG_CONFIG_HOME/demo` with the
/// same file name makes it a project candidate as well. Assembly deduplicates
/// the path into one required entry belonging to both scopes, so both walks
/// attempt it — and both would report its absence. A caller reading two
/// identical failures would reasonably believe two files are missing, and the
/// aggregate would double-count one defect.
#[test]
fn stack_scopes_reports_a_shared_required_path_once() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let xdg = temp.path().join("xdg");
    let selected = xdg.join("demo/config.toml");

    let discovery = ConfigDiscovery::builder("demo")
        .config_file_name("config.toml")
        .project_file_name("config.toml")
        .clear_project_roots()
        .add_project_root(xdg.join("demo"))
        .env_var("DEMO_CONFIG")
        .env_source(Arc::new(
            MapEnv::new()
                .with_var("XDG_CONFIG_HOME", &xdg)
                .with_var("DEMO_CONFIG", &selected),
        ))
        .build();

    let outcome = discovery.compose_scoped_layers(
        AutomaticMode::StackScopes,
        &[DiscoveryScope::User, DiscoveryScope::Project],
    );

    ensure!(
        outcome.value.is_empty(),
        "the missing shared path should contribute no layers"
    );
    ensure!(
        outcome.required_errors.len() == 1,
        "one missing path shared by two scopes should be one required error, got {}",
        outcome.required_errors.len()
    );
    ensure!(
        outcome.optional_errors.is_empty(),
        "the selector is explicit, so its failure must not be optional"
    );
    Ok(())
}
