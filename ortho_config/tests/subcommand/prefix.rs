//! Prefix-handling tests for subcommand wrappers.

use anyhow::{Context as _, Result, ensure};
use cap_std::{ambient_authority, fs::Dir};
use clap::Parser;
use ortho_config::{
    MapEnv, OrthoConfig, SubcommandFileContext, load_and_merge_subcommand_for_with_sources_at,
};
use rstest::rstest;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use super::fixtures::{IsolatedRoot, isolated_root};

#[derive(Debug, Deserialize, Serialize, Parser, OrthoConfig, Default, PartialEq)]
#[ortho_config(prefix = "APP_")]
#[command(name = "test")]
struct PrefixedCfg {
    foo: Option<String>,
}

/// Confirms the configured struct prefix is used by the wrapper loader.
#[rstest]
fn wrapper_uses_struct_prefix(isolated_root: Result<IsolatedRoot>) -> Result<()> {
    let isolated = isolated_root?;
    let discovery = isolated.discovery();
    let directory = Dir::open_ambient_dir(isolated.path(), ambient_authority())
        .context("open prefixed wrapper fixture directory")?;
    directory
        .write(".app.toml", b"[cmds.test]\nfoo = \"val\"")
        .context("write prefixed wrapper fixture")?;
    let cfg = load_and_merge_subcommand_for_with_sources_at(
        &PrefixedCfg::default(),
        SubcommandFileContext::new(isolated.path(), &discovery),
        Arc::new(MapEnv::new().with_var("APP_CMDS_TEST_FOO", "env")),
    )
    .context("merge prefixed injected defaults")?;
    ensure!(
        cfg.foo.as_deref() == Some("env"),
        "expected env, got {:?}",
        cfg.foo
    );
    Ok(())
}

#[derive(Debug, Deserialize, Serialize, Parser, OrthoConfig, Default, PartialEq)]
#[command(name = "test")]
struct UnprefixedCfg {
    foo: Option<String>,
}

#[rstest]
#[case::toml(".toml")]
#[cfg_attr(feature = "json5", case::json(".json"))]
#[cfg_attr(feature = "json5", case::json5(".json5"))]
#[cfg_attr(feature = "yaml", case::yaml(".yaml"))]
#[cfg_attr(feature = "yaml", case::yml(".yml"))]
fn empty_prefix_ignores_unrelated_files(
    isolated_root: Result<IsolatedRoot>,
    #[case] file: &str,
) -> Result<()> {
    let root = isolated_root?;
    let dir = Dir::open_ambient_dir(root.path(), ambient_authority())?;
    dir.create_dir("home")?;
    let home = root.path().join("home");
    let discovery = root.discovery().with_var("HOME", &home);
    let context = SubcommandFileContext::new(root.path(), &discovery);
    for location in [dir.open_dir("home")?, dir] {
        location.write(file, b"invalid = [")?;
        let merged = load_and_merge_subcommand_for_with_sources_at(
            &UnprefixedCfg::default(),
            context,
            Arc::new(MapEnv::new()),
        )?;
        ensure!(merged.foo.is_none(), "unexpected value from {file}");
    }
    Ok(())
}

#[rstest]
#[case::legacy_only(None, None, None)]
#[case::environment(Some("env"), None, Some("env"))]
#[case::cli(Some("env"), Some("cli"), Some("cli"))]
fn empty_prefix_uses_the_documented_namespace(
    isolated_root: Result<IsolatedRoot>,
    #[case] variable: Option<&str>,
    #[case] argument: Option<&str>,
    #[case] expected: Option<&str>,
) -> Result<()> {
    let root = isolated_root?;
    let discovery = root.discovery();
    let mut env = MapEnv::new().with_var("_CMDS_TEST_FOO", "legacy");
    if let Some(value) = variable {
        env = env.with_var("CMDS_TEST_FOO", value);
    }
    let cli = UnprefixedCfg {
        foo: argument.map(str::to_owned),
    };
    let merged = load_and_merge_subcommand_for_with_sources_at(
        &cli,
        SubcommandFileContext::new(root.path(), &discovery),
        Arc::new(env),
    )?;
    ensure!(merged.foo.as_deref() == expected, "got {merged:?}");
    Ok(())
}
