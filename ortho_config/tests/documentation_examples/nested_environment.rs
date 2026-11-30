//! Executable contracts for the nested-environment examples.
//!
//! The sibling listing must load every variable it publishes, and the
//! collision body must remain the leading text of the diagnostic a
//! scalar/object conflict reports.

use anyhow::{Context, Result, ensure};
use figment::Figment;
use ortho_config::{CsvEnv, MapEnv};
use serde::Deserialize;
use std::sync::Arc;

use crate::documentation_examples::documented_example;

/// The nested-environment examples are executable contracts: the sibling body
/// must load every variable it lists, and the collision body must be the
/// leading text of the diagnostic a scalar/object conflict reports.
#[test]
fn nested_environment_examples_match_the_provider() -> Result<()> {
    let siblings = documented_example("guide-csv-env-siblings")?;
    ensure!(
        siblings.language == "plaintext",
        "guide-csv-env-siblings should be a plaintext example"
    );
    let source = variables_from(&siblings.body)?;
    let settings: NestedSettings = Figment::from(
        CsvEnv::prefixed("APP_")
            .split("__")
            .with_source(Arc::new(source)),
    )
    .extract()
    .context("extract the documented sibling example")?;
    ensure!(
        settings.database.url == "postgres://localhost/app",
        "the documented sibling URL should load: got {:?}",
        settings.database.url
    );
    ensure!(
        settings.database.pool_size == 8,
        "the documented sibling pool size should load: got {}",
        settings.database.pool_size
    );

    let collision = documented_example("guide-csv-env-collision")?;
    ensure!(
        collision.language == "plaintext",
        "guide-csv-env-collision should be a plaintext example"
    );
    let collision_source = Arc::new(
        MapEnv::new()
            .with_var("APP_DATABASE", "postgres://localhost/app")
            .with_var("APP_DATABASE__URL", "postgres://localhost/app"),
    );
    let error = Figment::from(
        CsvEnv::prefixed("APP_")
            .split("__")
            .with_source(collision_source),
    )
    .extract::<NestedSettings>()
    .expect_err("a scalar parent and an object child must conflict");
    let message = error.to_string();
    ensure!(
        message.starts_with(collision.body.trim()),
        "the documented collision diagnostic drifted: {message}"
    );
    Ok(())
}

/// Parse the `KEY=value` lines of a documented environment listing.
fn variables_from(body: &str) -> Result<MapEnv> {
    let mut source = MapEnv::new();
    for line in body.lines().filter(|line| !line.trim().is_empty()) {
        let (key, value) = line
            .split_once('=')
            .with_context(|| format!("environment example line has no assignment: {line}"))?;
        source.insert(key.trim(), value.trim());
    }
    Ok(source)
}

#[derive(Debug, Deserialize)]
struct NestedSettings {
    database: NestedDatabase,
}

#[derive(Debug, Deserialize)]
struct NestedDatabase {
    url: String,
    pool_size: u32,
}
