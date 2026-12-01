//! Scoped composition keeps files whose names are not valid Unicode distinct.
//!
//! Layer de-duplication must key on the native canonical path. The UTF-8 path
//! carried for provenance replaces every invalid byte with U+FFFD, so two
//! different files — say `bad\xff/demo/config.toml` and
//! `bad\u{fffd}/demo/config.toml` — share a provenance string. Keying on that
//! string silently drops the second layer, which here is the project file and
//! therefore the one whose values should win.
//!
//! The fixtures are only constructible on Unix, where a path may hold arbitrary
//! bytes that are not valid UTF-8.

#![cfg(unix)]

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context as _, Result, ensure};
use cap_std::{ambient_authority, fs::Dir};
use ortho_config::declarative::merge_value;
use ortho_config::{AutomaticMode, ConfigDiscovery, DiscoveryScope, MapEnv};

/// Write `body` to a native relative path beneath `root`.
///
/// The path is kept as an `OsStr` so the invalid byte is never converted
/// through UTF-8. `cap_std::fs::Dir` accepts native paths, which keeps the
/// fixture inside the directory handle the caller supplied.
fn write_native(root: &Path, relative: &OsStr, body: &str) -> Result<()> {
    let dir = Dir::open_ambient_dir(root, ambient_authority()).context("open the fixture root")?;
    let target = PathBuf::from(relative);
    if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
        dir.create_dir_all(parent)
            .with_context(|| format!("create fixture directory {}", parent.display()))?;
    }
    dir.write(&target, body.as_bytes())
        .with_context(|| format!("write fixture {}", target.display()))?;
    Ok(())
}

/// Merge layers into one value, in application order, so the last wins.
fn merge_layers(layers: Vec<ortho_config::MergeLayer<'static>>) -> serde_json::Value {
    let mut merged = serde_json::Value::Null;
    for layer in layers {
        merge_value(&mut merged, layer.into_value());
    }
    merged
}

/// Two distinct non-Unicode files both contribute, and the project one wins.
///
/// The user scope reads `bad\u{fffd}/demo/config.toml`; the project scope reads
/// `bad\xff/demo/config.toml`. Their provenance strings are identical, so a
/// lossy deduplication key would discard the project layer and leave the user
/// value in force. The layer count is asserted before the winning value, since
/// a single surviving layer could otherwise produce a plausible-looking result
/// for the wrong reason.
#[test]
fn scoped_composition_keeps_distinct_non_unicode_files() -> Result<()> {
    let temp = tempfile::tempdir().context("create the fixture root")?;
    let root = temp.path();
    let replacement = "bad\u{fffd}";
    let invalid = OsStr::from_bytes(b"bad\xff");

    write_native(
        root,
        OsStr::from_bytes(format!("{replacement}/demo/config.toml").as_bytes()),
        "value = 1\n",
    )?;
    write_native(
        root,
        OsStr::from_bytes(b"bad\xff/demo/config.toml"),
        "value = 2\n",
    )?;

    let discovery = ConfigDiscovery::builder("demo")
        .config_file_name("config.toml")
        .project_file_name("config.toml")
        .clear_project_roots()
        .add_project_root(root.join(invalid).join("demo"))
        .env_source(Arc::new(
            MapEnv::new().with_var("XDG_CONFIG_HOME", root.join(replacement)),
        ))
        .build();

    let outcome = discovery.compose_scoped_layers(
        AutomaticMode::StackScopes,
        &[DiscoveryScope::User, DiscoveryScope::Project],
    );

    ensure!(
        outcome.required_errors.is_empty() && outcome.optional_errors.is_empty(),
        "composition should be clean: {:?} / {:?}",
        outcome.required_errors,
        outcome.optional_errors,
    );
    ensure!(
        outcome.value.len() == 2,
        "two distinct files should contribute two layers, got {}",
        outcome.value.len()
    );

    let merged = merge_layers(outcome.value);
    ensure!(
        merged.get("value") == Some(&serde_json::json!(2)),
        "the project layer should win with value 2, got {merged}"
    );
    Ok(())
}
