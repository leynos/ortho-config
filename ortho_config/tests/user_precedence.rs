//! Public discovery order with competing system and user files.

#[path = "support/layer_assertions.rs"]
mod layer_assertions;
#[path = "support/scoped_fixtures.rs"]
mod scoped_fixtures;

use anyhow::{Context, Result, ensure};
use ortho_config::{AutomaticMode, ConfigDiscovery, DiscoveryScope, MapEnv};
use rstest::rstest;
use std::sync::Arc;

#[rstest]
#[case("HOME", ".demo.toml")]
#[case("HOME", ".config/demo/config.toml")]
#[case("APPDATA", "demo/config.toml")]
#[case("LOCALAPPDATA", "demo/config.toml")]
fn flat_user_preference_preserves_stacking_and_required_paths(
    #[case] variable: &str,
    #[case] relative: &str,
) -> Result<()> {
    let root = tempfile::tempdir()?;
    let user = root.path().join("user");
    let system = root.path().join("system");
    let user_file = user.join(relative);
    let system_file = system.join("demo/config.toml");
    scoped_fixtures::write_config(&user_file, 1)?;
    scoped_fixtures::write_config(&system_file, 2)?;
    let env = MapEnv::new()
        .with_var(variable, user)
        .with_var("XDG_CONFIG_DIRS", system)
        .with_var("DEMO_PATH", root.path().join("missing.toml"));
    let builder = ConfigDiscovery::builder("demo")
        .env_source(Arc::new(env))
        .add_project_root(root.path());
    let default = builder.clone().build().compose_layers();
    layer_assertions::assert_layer_path(
        default.value.first().context("missing default")?,
        &system_file,
    )?;
    let preferred = builder.prefer_user_config();
    let discovery = preferred.clone().build();
    let flat = discovery.compose_layers();
    layer_assertions::assert_layer_path(
        flat.value.first().context("missing user file")?,
        &user_file,
    )?;
    let stacked = discovery.compose_scoped_layers(
        AutomaticMode::StackScopes,
        &[DiscoveryScope::User, DiscoveryScope::System],
    );
    ensure!(stacked.value.len() == 2, "both scopes must contribute");
    ensure!(
        layer_assertions::merge_layers(stacked.value).get("value") == Some(&serde_json::json!(2)),
        "system must win when applied last"
    );
    let selected = preferred.env_var("DEMO_PATH").build().compose_layers();
    ensure!(
        !selected.required_errors.is_empty(),
        "missing selector must still fail"
    );
    Ok(())
}
