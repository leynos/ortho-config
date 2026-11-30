//! Boundary tests for the `extends` depth limit and cycle precedence.
//!
//! The plain and layered loaders must apply the same bound and the same cycle
//! diagnosis, so one table pairs each loader with each boundary. The setup and
//! assertion shape is identical across rows; only the loader, the chain depth,
//! and the closing edge differ.

use super::super::loader::{
    FileLayerChain, MAX_EXTENDS_DEPTH, load_config_file, load_config_file_as_chain,
};
use super::with_fresh_root;
use crate::OrthoError;
use anyhow::{Context, Result, anyhow, ensure};
use rstest::rstest;
use serde_json::Value as JsonValue;
use std::path::Path;
use std::sync::Arc;

use super::extends_chain_builder::{
    ENTRY_FILE, beyond_limit, close_loop_at_root, far_beyond_limit, file_label,
    first_rejected_link, leaf_level, link_file, write_chain,
};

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
                assert_depth_diagnostic(error.as_ref(), "link_0.toml")
            }
            None => assert_leaf_level(case, current),
        }
    })
}

/// The file past the limit is rejected before it is parsed.
///
/// The first link the walk would reject is invalid TOML. If either loader
/// parsed it before enforcing the bound, the malformed document would surface
/// as a file error; the depth diagnostic proves the file was never read. Each
/// loader is checked at one file past the limit and at twice the limit, so the
/// rejection is not specific to a bordering chain.
#[rstest]
#[case::plain_one_past(false, beyond_limit())]
#[case::layered_one_past(true, beyond_limit())]
#[case::plain_far_past(false, far_beyond_limit())]
#[case::layered_far_past(true, far_beyond_limit())]
fn the_file_past_the_limit_is_not_parsed(
    #[case] is_layered: bool,
    #[case] depth: usize,
) -> Result<()> {
    with_fresh_root(|dir, _root, current| {
        write_chain(dir, depth)?;
        let rejected = link_file(first_rejected_link(depth));
        dir.write(&rejected, b"not = [valid")?;
        let error = if is_layered {
            expect_failure(
                load_config_file_as_chain(current),
                ExpectedError::DepthLimit,
            )?
        } else {
            expect_failure(load_config_file(current), ExpectedError::DepthLimit)?
        };
        assert_depth_diagnostic(error.as_ref(), &rejected)
    })
}

/// Assert the depth diagnostic names the limit, the requested file, and the
/// rejected file.
///
/// The rendered chain lists every admitted file and then the rejected one, so
/// it always has one path more than the limit. `rejected` is the file name the
/// walk refused; a one-past chain rejects `link_0.toml`, while a deeper chain
/// rejects a higher-numbered link.
///
/// A row that expects a cycle returns early: its variant was already asserted,
/// and a cycle legitimately carries no depth limit.
fn assert_depth_diagnostic(error: &OrthoError, rejected: &str) -> Result<()> {
    let OrthoError::ExtendsDepthExceeded { limit, chain } = error else {
        return Ok(());
    };
    ensure!(
        *limit == MAX_EXTENDS_DEPTH,
        "unexpected limit {limit}; expected {MAX_EXTENDS_DEPTH}"
    );
    let paths: Vec<&str> = chain.split(" -> ").collect();
    ensure!(
        paths.len() == MAX_EXTENDS_DEPTH + 1,
        "unexpected chain length {}; expected {}",
        paths.len(),
        MAX_EXTENDS_DEPTH + 1
    );
    ensure!(
        paths.first().is_some_and(|path| path.ends_with(ENTRY_FILE)),
        "chain should start at the requested file: {chain}"
    );
    ensure!(
        paths.last().is_some_and(|path| path.ends_with(rejected)),
        "chain should end at the rejected file {rejected}: {chain}"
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
