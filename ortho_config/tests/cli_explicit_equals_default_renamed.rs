//! Regression coverage for CLI values whose spellings differ by namespace.
//!
//! The synthetic CLI struct serializes under the Rust member name, while
//! `#[serde(rename = "...")]` changes the configuration key and
//! `#[arg(id = "...")]` changes the clap lookup. These cases pin that an
//! explicit CLI value is read from the member key, stored under the
//! configuration's deserialization key, and still outranks an environment
//! value when it equals the configured default. Both layers must also agree on
//! that key when the field carries an alias or a serialize-only rename.

#[path = "support/hermetic_env.rs"]
mod hermetic_env;

#[path = "cli_explicit_equals_default_renamed/matrix.rs"]
mod matrix;

use anyhow::{Context as _, Result, anyhow, ensure};
use camino::Utf8Path;
use cap_std::{ambient_authority, fs_utf8::Dir};
use clap::Parser;
use hermetic_env::hermetic;
use ortho_config::{MapEnv, MergeLayer, MergeProvenance, OrthoConfig};
use rstest::rstest;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::sync::Arc;

/// Configuration whose field spellings differ across namespaces.
#[derive(Debug, Parser, Deserialize, Serialize, OrthoConfig)]
#[command(name = "renamed-defaults")]
#[ortho_config(prefix = "EQRN_")]
struct RenamedDefaults {
    /// Rust member and CLI flag `port`; configuration key `service_port`.
    ///
    /// The alias makes the pre-rename key a second accepted spelling. Both
    /// layers must still emit only `service_port`, or deserialization sees the
    /// same field twice.
    #[serde(rename = "service_port", alias = "port")]
    #[ortho_config(default = 443)]
    port: u16,
    /// Rust member and CLI flag `mode`; clap argument ID `listen_mode`.
    #[arg(id = "listen_mode")]
    #[ortho_config(default = String::from("fast"))]
    mode: String,
    /// Rust member `wire`; serialization key `wire_port`, deserialization `wire`.
    #[serde(rename(serialize = "wire_port"))]
    #[ortho_config(default = 8080)]
    wire: u16,
    /// Rust member `routes`; configuration key `route_names`, appended.
    ///
    /// The collection strategy must read the configuration key, so a renamed
    /// vector still appends rather than replacing or bypassing its rule.
    #[serde(rename = "route_names", alias = "routes", alias = "old_routes")]
    #[ortho_config(default = vec![String::from("base")], merge_strategy = "append")]
    routes: Vec<String>,
    /// Rust member `limits`; alias `old_limits`; replaced wholesale.
    #[serde(alias = "old_limits", alias = "legacy_limits", default)]
    #[clap(skip)]
    #[ortho_config(skip_cli, merge_strategy = "replace")]
    limits: std::collections::BTreeMap<String, u32>,
}

/// Write `contents` to `app.toml` beneath `root`.
fn write_config_with(root: &Utf8Path, contents: &[u8]) -> Result<()> {
    let cap = Dir::open_ambient_dir(root, ambient_authority()).context("open fixture dir")?;
    cap.write("app.toml", contents).context("write app.toml")?;
    Ok(())
}

/// Write an empty `app.toml` beneath `root`.
fn write_config(root: &Utf8Path) -> Result<()> {
    write_config_with(root, &[])
}

/// A file spelling the field under an accepted alias still loads.
///
/// The defaults layer names the field under its canonical deserialization key.
/// A lower layer that uses the accepted alias must be accepted without a
/// duplicate-field error, and the alias value must win over the default.
#[rstest]
#[case::file_uses_the_accepted_alias("port = 8443", 8443)]
#[case::file_uses_the_canonical_key("service_port = 8443", 8443)]
fn an_alias_spelling_replaces_the_default(#[case] file: &str, #[case] expected: u16) -> Result<()> {
    let dir = tempfile::tempdir().context("create fixture dir")?;
    let root = Utf8Path::from_path(dir.path())
        .ok_or_else(|| anyhow!("temporary fixture path is not UTF-8"))?
        .to_owned();
    let contents = format!("{file}\n");
    write_config_with(&root, contents.as_bytes())?;

    let environment = MapEnv::new()
        .with_var("HOME", root.join("home-empty").as_std_path())
        .with_var("EQRN_CONFIG_PATH", root.join("app.toml").as_std_path())
        .with_var("EQRN_MODE", "slow")
        .with_var("EQRN_WIRE", "9090");
    let env = hermetic(environment, root.as_std_path());

    let composition = RenamedDefaults::compose_layers_from_iter_with_env(["prog"], Arc::new(env));
    let (layers, errors) = composition.into_parts();
    ensure!(errors.is_empty(), "composition errors: {errors:?}");

    let scenario = format!("the file spelled the field as `{file}`");
    let merged = RenamedDefaults::merge_from_layers(layers)
        .map_err(|err| anyhow!(err))
        .with_context(|| scenario.clone())?;
    ensure!(
        merged.port == expected,
        "{scenario}: expected port {expected}, got {}",
        merged.port
    );
    Ok(())
}

/// Merge `incoming` over the fixture's default layers.
///
/// Every collection case starts from the same defaults, so one helper keeps
/// the tests about their own spelling rather than the baseline.
fn merge_over_defaults(values: serde_json::Value) -> Result<RenamedDefaults> {
    let incoming = MergeLayer::file(Cow::Owned(values), None);
    let baseline = MergeLayer::defaults(Cow::Owned(serde_json::json!({
        "service_port": 443,
        "mode": "fast",
        "wire": 8080,
        "route_names": ["base"],
    })));
    RenamedDefaults::merge_from_layers(vec![baseline, incoming])
        .map_err(|err| anyhow!(err))
        .context("merge the collection layers")
}

/// A renamed collection still appends across layers.
#[test]
fn a_renamed_collection_appends_across_layers() -> Result<()> {
    let merged = merge_over_defaults(serde_json::json!({ "route_names": ["extra"] }))?;
    ensure!(
        merged.routes == ["base", "extra"],
        "the renamed append collection must keep the lower layer's item first, got {:?}",
        merged.routes
    );
    Ok(())
}

/// An append collection supplied under an accepted alias is still appended.
#[test]
fn an_aliased_collection_appends_across_layers() -> Result<()> {
    let merged = merge_over_defaults(serde_json::json!({ "routes": ["extra"] }))?;
    ensure!(
        merged.routes == ["base", "extra"],
        "the aliased append collection must keep the lower layer's item first, got {:?}",
        merged.routes
    );
    Ok(())
}

/// An append vector supplied under two accepted spellings keeps the canonical.
#[test]
fn an_ambiguous_append_collection_keeps_the_canonical_value() -> Result<()> {
    let merged = merge_over_defaults(serde_json::json!({
        "route_names": ["canonical"],
        "routes": ["alias"],
    }))?;
    ensure!(
        merged.routes == ["base", "canonical"],
        "the canonical spelling must win and append to the lower layer, got {:?}",
        merged.routes
    );
    Ok(())
}

/// A replacement map supplied under two accepted spellings keeps the canonical.
#[test]
fn an_ambiguous_replacement_map_keeps_the_canonical_value() -> Result<()> {
    let merged = merge_over_defaults(serde_json::json!({
        "limits": { "canonical": 1 },
        "old_limits": { "alias": 2 },
    }))?;
    let keys: Vec<&str> = merged.limits.keys().map(String::as_str).collect();
    ensure!(
        keys == ["canonical"],
        "the canonical map must replace the lower map wholesale, got {keys:?}"
    );
    Ok(())
}

/// Two aliases and no canonical key keep the first declared alias.
#[test]
fn several_aliases_select_the_first_declared_for_collections() -> Result<()> {
    let merged = merge_over_defaults(serde_json::json!({
        "routes": ["first"],
        "old_routes": ["second"],
        "old_limits": { "first": 1 },
        "legacy_limits": { "second": 2 },
    }))?;
    ensure!(
        merged.routes == ["base", "first"],
        "the first declared alias must supply the append value, got {:?}",
        merged.routes
    );
    let keys: Vec<&str> = merged.limits.keys().map(String::as_str).collect();
    ensure!(
        keys == ["first"],
        "the first declared alias must supply the replacement map, got {keys:?}"
    );
    Ok(())
}
