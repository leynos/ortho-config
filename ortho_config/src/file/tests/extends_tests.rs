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
use serde_json::Value as JsonValue;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::extends_chain_builder::{
    ENTRY_FILE, beyond_limit, close_loop_at_root, file_label, leaf_level, write_chain,
};

/// One accepted or rejected `extends` value.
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
    let actual = get_extends(&figment, Path::new("cfg.toml"));
    match expected {
        ExtCase::Ok(accepted) => {
            let ext = to_anyhow(actual)?;
            ensure!(
                ext == accepted,
                "unexpected extends result {ext:?}; expected {accepted:?}"
            );
        }
        ExtCase::Err(fragment) => {
            let err = expect_extends_error(actual, "get_extends")?;
            // The malformed-value cases must stay a file error: the path in the
            // variant is what tells a user which document to correct.
            let OrthoError::File { path, source } = err.as_ref() else {
                return Err(anyhow!("expected OrthoError::File, received {err:?}"));
            };
            ensure!(path.ends_with("cfg.toml"), "unexpected file path {path:?}");
            ensure!(
                source.to_string().contains(fragment),
                "unexpected error source {source}; expected fragment {fragment}"
            );
        }
    }
    Ok(())
}

/// Assert an `extends` query failed and return the typed error.
fn expect_extends_error(
    result: crate::OrthoResult<Option<PathBuf>>,
    operation: &str,
) -> Result<Arc<OrthoError>> {
    match result {
        Ok(value) => Err(anyhow!("expected {operation} to fail, got {value:?}")),
        Err(err) => Ok(err),
    }
}

/// A failing load: the message reported when the load unexpectedly succeeds,
/// and the fragment the actual error must contain.
struct LoadFailure {
    unexpected_success: &'static str,
    expected_fragment: &'static str,
}

/// Drive one failing `extends` case: stage fixtures, then assert the error.
///
/// `setup` receives the isolation root's [`Dir`] and returns the entry
/// document to load, so each case describes only the filesystem state that
/// provokes its failure. Asserting on an error *fragment* rather than an exact
/// string keeps the case coupled to the diagnosis, not to incidental wording.
fn expect_load_failure<F>(setup: F, failure: &LoadFailure) -> Result<()>
where
    F: FnOnce(&Dir) -> io::Result<String>,
{
    with_fresh_root(|dir, _root, current| {
        let config = setup(dir).map_err(|err| anyhow!(err))?;
        // The setup names the selected file's own contents; writing them as
        // the entry file is what makes the load observe the case's state.
        dir.write(ENTRY_FILE, config.as_bytes())?;
        let Err(err) = load_config_file(current) else {
            return Err(anyhow!(failure.unexpected_success));
        };
        ensure!(
            err.to_string().contains(failure.expected_fragment),
            "unexpected extends error {err}; expected fragment {}",
            failure.expected_fragment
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
    LoadFailure {
        unexpected_success: "expected the load to fail when base is not a regular file",
        expected_fragment: "not a regular file",
    }
)]
#[case::empty_extends(
    |root: &Dir| {
        root.write("base.toml", b"")?;
        Ok("extends = \"\"".to_owned())
    },
    LoadFailure {
        unexpected_success: "expected the load to fail when extends value is empty",
        expected_fragment: "non-empty",
    }
)]
fn load_error_cases<F>(#[case] setup: F, #[case] failure: LoadFailure) -> Result<()>
where
    F: FnOnce(&Dir) -> io::Result<String>,
{
    expect_load_failure(setup, &failure)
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

/// A successful load, named for diagnostics.
#[derive(Clone, Copy)]
enum ExpectedLoad {
    ChainAtLimit,
    LegalChain,
}

impl ExpectedLoad {
    /// Name the load in a failure message.
    const fn describe(self) -> &'static str {
        match self {
            Self::ChainAtLimit => "a chain at the limit",
            Self::LegalChain => "a legal chain",
        }
    }
}

/// The error variant a boundary row must produce.
#[derive(Clone, Copy, Debug)]
enum ExpectedError {
    DepthLimit,
    Cycle,
}

impl ExpectedError {
    /// Name the variant in a failure message.
    const fn describe(self) -> &'static str {
        match self {
            Self::DepthLimit => "ExtendsDepthExceeded",
            Self::Cycle => "CyclicExtends",
        }
    }

    /// Whether `error` is the variant this row expects.
    fn matches(self, error: &OrthoError) -> bool {
        match self {
            Self::DepthLimit => matches!(error, OrthoError::ExtendsDepthExceeded { .. }),
            Self::Cycle => matches!(error, OrthoError::CyclicExtends { .. }),
        }
    }
}

/// Assert a load succeeds, or report which load was expected.
fn expect_success<T>(result: crate::OrthoResult<T>, expected: ExpectedLoad) -> Result<T> {
    match result {
        Ok(value) => Ok(value),
        Err(err) => Err(anyhow!(
            "expected {} to load, received {err}",
            expected.describe()
        )),
    }
}

/// Assert a load fails with `expected` and return the typed error.
fn expect_failure<T>(
    result: crate::OrthoResult<T>,
    expected: ExpectedError,
) -> Result<Arc<OrthoError>> {
    let Err(error) = result else {
        return Err(anyhow!(
            "expected {}, but the load succeeded",
            expected.describe()
        ));
    };
    ensure!(
        expected.matches(&error),
        "expected {}, received {error:?}",
        expected.describe()
    );
    Ok(error)
}

/// Which loader and boundary condition one table row exercises.
#[derive(Clone, Copy, Debug)]
enum BoundaryCase {
    PlainAtLimit,
    LayeredAtLimit,
    PlainBeyondLimit,
    LayeredBeyondLimit,
    PlainNearLimitCycle,
    LayeredNearLimitCycle,
}

impl BoundaryCase {
    /// Whether the row loads the layered chain rather than the merged figment.
    const fn is_layered(self) -> bool {
        matches!(
            self,
            Self::LayeredAtLimit | Self::LayeredBeyondLimit | Self::LayeredNearLimitCycle
        )
    }

    /// Whether the row builds a chain longer than the bound.
    const fn is_beyond_limit(self) -> bool {
        matches!(self, Self::PlainBeyondLimit | Self::LayeredBeyondLimit)
    }

    /// Whether the row closes the chain into a loop at the limit.
    const fn is_cycle(self) -> bool {
        matches!(
            self,
            Self::PlainNearLimitCycle | Self::LayeredNearLimitCycle
        )
    }

    /// The error the row must produce, or `None` when it must load.
    const fn expected_error(self) -> Option<ExpectedError> {
        if self.is_cycle() {
            Some(ExpectedError::Cycle)
        } else if self.is_beyond_limit() {
            Some(ExpectedError::DepthLimit)
        } else {
            None
        }
    }
}

/// Both loaders admit a chain at the limit and reject one past it.
///
/// The rows pair each loader with each boundary. The near-limit rows build a
/// chain of exactly [`MAX_EXTENDS_DEPTH`] files and close it into a loop, so
/// the repeated path arrives when the depth check would also fire; the cycle
/// diagnosis must win. Merging the rows keeps one shape for the shared setup
/// and assertions, which is what makes the boundaries comparable at a glance.
#[rstest]
#[case::plain_at_limit(BoundaryCase::PlainAtLimit)]
#[case::layered_at_limit(BoundaryCase::LayeredAtLimit)]
#[case::plain_beyond_limit(BoundaryCase::PlainBeyondLimit)]
#[case::layered_beyond_limit(BoundaryCase::LayeredBeyondLimit)]
#[case::plain_near_limit_cycle(BoundaryCase::PlainNearLimitCycle)]
#[case::layered_near_limit_cycle(BoundaryCase::LayeredNearLimitCycle)]
fn both_loaders_enforce_the_chain_boundary(#[case] case: BoundaryCase) -> Result<()> {
    with_fresh_root(|dir, _root, current| {
        let depth = if case.is_beyond_limit() {
            beyond_limit()
        } else {
            MAX_EXTENDS_DEPTH
        };
        write_chain(dir, depth)?;
        if case.is_cycle() {
            close_loop_at_root(dir)?;
        }
        match case.expected_error() {
            Some(expected) => {
                let error = if case.is_layered() {
                    expect_failure(load_config_file_as_chain(current), expected)?
                } else {
                    expect_failure(load_config_file(current), expected)?
                };
                assert_depth_diagnostic(error.as_ref())
            }
            None => assert_leaf_level(case, current),
        }
    })
}

/// Assert the depth diagnostic names the limit and both ends of the chain.
///
/// A row that expects a cycle returns early: its variant was already asserted,
/// and a cycle legitimately carries no depth limit.
fn assert_depth_diagnostic(error: &OrthoError) -> Result<()> {
    let OrthoError::ExtendsDepthExceeded { limit, chain } = error else {
        return Ok(());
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
}

/// Assert a chain at the limit loads and its deepest layer wins.
fn assert_leaf_level(case: BoundaryCase, current: &Path) -> Result<()> {
    let expected = i128::from(leaf_level(MAX_EXTENDS_DEPTH));
    let observed = if case.is_layered() {
        let chain = expect_success(
            load_config_file_as_chain(current),
            ExpectedLoad::ChainAtLimit,
        )?
        .context("a chain at the limit must be present")?;
        ensure!(
            chain.values.len() == MAX_EXTENDS_DEPTH,
            "unexpected layer count {}; expected {MAX_EXTENDS_DEPTH}",
            chain.values.len()
        );
        let (value, _) = chain
            .values
            .last()
            .context("a chain must record its leaf layer")?;
        value
            .get("level")
            .and_then(JsonValue::as_i64)
            .map(i128::from)
    } else {
        let merged = expect_success(load_config_file(current), ExpectedLoad::ChainAtLimit)?
            .context("a chain at the limit must be present")?;
        merged
            .find_value("level")
            .ok()
            .and_then(|level| level.to_i128())
    };
    ensure!(
        observed == Some(expected),
        "unexpected leaf level {observed:?}; expected {expected}"
    );
    Ok(())
}

/// The chain loader records a legal chain ancestor-first, one layer per file.
#[test]
fn chain_loader_records_layers_ancestor_first() -> Result<()> {
    with_fresh_root(|dir, _root, current| {
        write_chain(dir, 4)?;
        let chain: FileLayerChain =
            expect_success(load_config_file_as_chain(current), ExpectedLoad::LegalChain)?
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
