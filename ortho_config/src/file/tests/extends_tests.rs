//! Tests covering `extends` handling, traversal bounds, and cycle detection.

use super::super::extends::{get_extends, merge_parent};
use super::super::loader::{
    FileLayerChain, MAX_EXTENDS_DEPTH, load_config_file, load_config_file_as_chain,
};
use super::super::path::resolve_base_path;
use super::{to_anyhow, with_fresh_root};
use crate::OrthoError;
use anyhow::{Context, Result, anyhow, ensure};
use cap_std::fs::Dir;
use figment::{
    Figment,
    providers::{Format, Toml},
};
use rstest::rstest;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::extends_chain_builder::{
    ENTRY_FILE, beyond_limit, close_loop_at_root, file_label, leaf_level, write_chain,
};

enum ExtCase {
    Ok(Option<PathBuf>),
    Err(&'static str),
}

#[rstest]
#[case(
    "extends = \"base.toml\"",
    ExtCase::Ok(Some(PathBuf::from("base.toml")))
)]
#[case("foo = \"bar\"", ExtCase::Ok(None))]
#[case("extends = 1", ExtCase::Err("must be a string"))]
#[case("extends = \"\"", ExtCase::Err("non-empty"))]
#[case("extends = \"dir\"", ExtCase::Ok(Some(PathBuf::from("dir"))))]
fn get_extends_cases(#[case] input: &str, #[case] expected: ExtCase) -> Result<()> {
    let figment = Figment::from(Toml::string(input));
    match expected {
        ExtCase::Ok(exp) => {
            let ext = to_anyhow(get_extends(&figment, Path::new("cfg.toml")))?;
            ensure!(
                ext == exp,
                "unexpected extends result {ext:?}; expected {exp:?}"
            );
        }
        ExtCase::Err(msg) => match get_extends(&figment, Path::new("cfg.toml")) {
            Ok(value) => {
                return Err(anyhow!(
                    "expected extends to fail with message containing {msg}, got {value:?}"
                ));
            }
            Err(err) => ensure!(
                err.to_string().contains(msg),
                "unexpected extends error {err}; expected fragment {msg}"
            ),
        },
    }
    Ok(())
}

#[rstest]
#[case("extends = 1", "must be a string")]
#[case("extends = \"\"", "must be a non-empty string")]
fn get_extends_reports_error_with_file_variant(
    #[case] input: &str,
    #[case] expected_msg: &str,
) -> Result<()> {
    let figment = Figment::from(Toml::string(input));
    let err = match get_extends(&figment, Path::new("cfg.toml")) {
        Ok(value) => {
            return Err(anyhow!(
                "expected OrthoError::File but extends succeeded with {value:?}"
            ));
        }
        Err(err) => err,
    };
    match err.as_ref() {
        crate::OrthoError::File { path, source } => {
            ensure!(path.ends_with("cfg.toml"), "unexpected file path {path:?}");
            ensure!(
                source.to_string().contains(expected_msg),
                "unexpected error source {source}"
            );
        }
        other => return Err(anyhow!("expected OrthoError::File, received {other:?}")),
    }
    Ok(())
}

/// Drive one failing `extends` case: stage fixtures, then assert the error.
///
/// `setup` receives the isolation root's [`Dir`] and returns the entry
/// document to load, so each case describes only the filesystem state that
/// provokes its failure. Asserting on an error *fragment* rather than an exact
/// string keeps the case coupled to the diagnosis, not to incidental wording.
fn expect_load_failure<F>(setup: F, failure_message: &str, expected_fragment: &str) -> Result<()>
where
    F: FnOnce(&Dir) -> io::Result<String>,
{
    with_fresh_root(|dir, _root, current| {
        let config = setup(dir).map_err(|err| anyhow!(err))?;
        // The setup names the selected file's own contents; writing them as
        // the entry file is what makes the load observe the case's state.
        dir.write(ENTRY_FILE, config.as_bytes())?;
        let Err(err) = load_config_file(current) else {
            return Err(anyhow!(failure_message.to_owned()));
        };
        ensure!(
            err.to_string().contains(expected_fragment),
            "unexpected extends error {err}; expected fragment {expected_fragment}"
        );
        Ok(())
    })
}

/// Assert both spellings of `extends` resolve to the same parent document.
///
/// A relative base is resolved against the *current file's* directory, while
/// an absolute base is taken as given. Both must land on the fixture written
/// under the isolation root, so the merged `foo` is visible either way; if
/// the relative branch ever resolved against the process working directory,
/// only the absolute case would still pass.
#[rstest]
#[case::relative(false)]
#[case::absolute(true)]
fn load_resolves_relative_and_absolute_extends(#[case] is_abs: bool) -> Result<()> {
    with_fresh_root(|dir, root, current| {
        dir.write("base.toml", b"foo = \"base\"")?;
        let config = if is_abs {
            format!("extends = '{}'", root.join("base.toml").display())
        } else {
            String::from("extends = \"base.toml\"")
        };
        dir.write(ENTRY_FILE, config.as_bytes())?;
        let merged =
            to_anyhow(load_config_file(current))?.context("a present entry file must load")?;
        let value = merged
            .find_value("foo")
            .context("merged figment must contain foo value")?;
        ensure!(
            value.as_str() == Some("base"),
            "unexpected foo value {value:?}"
        );
        Ok(())
    })
}

/// Assert a parentless current path is rejected before any filesystem work.
///
/// An empty path has no parent, so a relative `extends` cannot be anchored.
/// The resolver must report that as a diagnosis rather than silently resolving
/// against the working directory or panicking.
#[test]
fn resolve_base_path_rejects_path_without_parent() -> Result<()> {
    let err = match resolve_base_path(Path::new(""), PathBuf::from("base.toml")) {
        Ok(path) => return Err(anyhow!("expected resolution to fail, got {path:?}")),
        Err(err) => err,
    };
    ensure!(
        err.to_string()
            .contains("Cannot determine parent directory"),
        "unexpected error {err}"
    );
    Ok(())
}

/// Table of `extends` values that must be rejected, each with its own fixture.
///
/// Both cases exercise a base that is *not* a readable regular file — a
/// directory, and an empty `extends` value. They are separate rows because
/// they fail at different stages: the first reaches the filesystem and is
/// refused for the file kind, the second is rejected on the value before any
/// read is attempted.
#[rstest]
#[case::not_regular_file(
    |root: &Dir| {
        root.create_dir("dir")?;
        Ok("extends = \"dir\"".to_owned())
    },
    "expected the load to fail when base is not a regular file",
    "not a regular file"
)]
#[case::empty_extends(
    |root: &Dir| {
        root.write("base.toml", b"")?;
        Ok("extends = \"\"".to_owned())
    },
    "expected the load to fail when extends value is empty",
    "non-empty"
)]
fn load_error_cases<F>(
    #[case] setup: F,
    #[case] failure_message: &str,
    #[case] expected_fragment: &str,
) -> Result<()>
where
    F: FnOnce(&Dir) -> io::Result<String>,
{
    expect_load_failure(setup, failure_message, expected_fragment)
}

#[test]
fn merge_parent_child_overrides_parent_on_conflicts() -> Result<()> {
    let parent = Figment::from(Toml::string("foo = \"parent\"\nbar = \"parent\""));
    let child = Figment::from(Toml::string("foo = \"child\""));
    let merged = merge_parent(child, parent);
    let foo = merged
        .find_value("foo")
        .context("merged figment must contain foo")?;
    ensure!(
        foo.as_str() == Some("child"),
        "unexpected foo value {foo:?}"
    );
    let bar = merged
        .find_value("bar")
        .context("merged figment must contain bar")?;
    ensure!(
        bar.as_str() == Some("parent"),
        "unexpected bar value {bar:?}"
    );
    Ok(())
}

/// Assert a load succeeds and return its error when it does not.
fn expect_success<T>(result: crate::OrthoResult<T>, what: &str) -> Result<T> {
    match result {
        Ok(value) => Ok(value),
        Err(err) => Err(anyhow!("expected {what} to load, received {err}")),
    }
}

/// Assert a load fails and return the typed error.
fn expect_failure<T>(result: crate::OrthoResult<T>, variant: &str) -> Result<Arc<OrthoError>> {
    match result {
        Ok(_) => Err(anyhow!("expected {variant}, but the load succeeded")),
        Err(err) => Ok(err),
    }
}

/// A chain exactly at the limit resolves, and its deepest value wins.
///
/// This is the boundary the bound must admit: a chain of
/// [`MAX_EXTENDS_DEPTH`] files is legal, so the off-by-one matters as much as
/// the rejection itself.
#[test]
fn chain_at_the_limit_resolves() -> Result<()> {
    with_fresh_root(|dir, _root, current| {
        write_chain(dir, MAX_EXTENDS_DEPTH)?;
        let merged = expect_success(load_config_file(current), "a chain at the limit")?
            .context("a chain at the limit must be present")?;
        let level = merged
            .find_value("level")
            .context("merged chain must carry the leaf level")?;
        ensure!(
            level.to_i128() == Some(i128::from(leaf_level(MAX_EXTENDS_DEPTH))),
            "unexpected level {level:?}; the deepest file must win"
        );
        Ok(())
    })
}

/// One file beyond the limit is refused with the dedicated error.
#[test]
fn chain_beyond_the_limit_is_refused() -> Result<()> {
    with_fresh_root(|dir, _root, current| {
        write_chain(dir, beyond_limit())?;
        let err = expect_failure(load_config_file(current), "ExtendsDepthExceeded")?;
        let OrthoError::ExtendsDepthExceeded { limit, chain } = err.as_ref() else {
            return Err(anyhow!("expected ExtendsDepthExceeded, received {err:?}"));
        };
        ensure!(
            *limit == MAX_EXTENDS_DEPTH,
            "unexpected limit {limit}; expected {MAX_EXTENDS_DEPTH}"
        );
        ensure!(
            chain.contains("link_0.toml"),
            "chain should reach the root ancestor: {chain}"
        );
        ensure!(
            chain.contains(ENTRY_FILE),
            "chain should name the requested file: {chain}"
        );
        Ok(())
    })
}

/// A cycle closed at the deepest admitted file is still reported as a cycle.
///
/// The chain is exactly at the limit, so the repeated path arrives while the
/// depth check would also fire. Cycle detection must win: the diagnosis is a
/// loop, not a size problem.
#[test]
fn cycle_near_the_limit_is_still_a_cycle() -> Result<()> {
    with_fresh_root(|dir, _root, current| {
        write_chain(dir, MAX_EXTENDS_DEPTH)?;
        close_loop_at_root(dir)?;
        let err = expect_failure(load_config_file(current), "CyclicExtends")?;
        ensure!(
            matches!(err.as_ref(), OrthoError::CyclicExtends { .. }),
            "a near-limit cycle must not be reported as a depth violation: {err:?}"
        );
        Ok(())
    })
}

/// The chain loader applies the same depth bound as the plain loader.
#[test]
fn chain_loader_bounds_depth() -> Result<()> {
    with_fresh_root(|dir, _root, current| {
        write_chain(dir, beyond_limit())?;
        let err = expect_failure(load_config_file_as_chain(current), "ExtendsDepthExceeded")?;
        ensure!(
            matches!(err.as_ref(), OrthoError::ExtendsDepthExceeded { .. }),
            "expected ExtendsDepthExceeded, received {err:?}"
        );
        Ok(())
    })
}

/// The chain loader applies the same cycle diagnosis as the plain loader.
#[test]
fn chain_loader_detects_cycles() -> Result<()> {
    with_fresh_root(|dir, _root, current| {
        write_chain(dir, 3)?;
        close_loop_at_root(dir)?;
        let err = expect_failure(load_config_file_as_chain(current), "CyclicExtends")?;
        ensure!(
            matches!(err.as_ref(), OrthoError::CyclicExtends { .. }),
            "expected CyclicExtends, received {err:?}"
        );
        Ok(())
    })
}

/// The chain loader records a legal chain ancestor-first, one layer per file.
#[test]
fn chain_loader_records_layers_ancestor_first() -> Result<()> {
    with_fresh_root(|dir, _root, current| {
        write_chain(dir, 4)?;
        let chain: FileLayerChain =
            expect_success(load_config_file_as_chain(current), "a legal chain")?
                .context("a legal chain must be present")?;
        let paths: Vec<String> = chain
            .values
            .iter()
            .map(|(_, path)| file_label(path.as_std_path()))
            .collect();
        ensure!(
            paths == vec!["link_0.toml", "link_1.toml", "link_2.toml", ENTRY_FILE],
            "unexpected layer order {paths:?}"
        );
        ensure!(
            chain
                .values
                .iter()
                .all(|(value, _)| value.get("extends").is_none()),
            "no layer may carry the extends key"
        );
        Ok(())
    })
}
