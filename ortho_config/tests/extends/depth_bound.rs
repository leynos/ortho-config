//! Integration coverage for the `extends` depth bound.
//!
//! These cases drive the public loader through the derived entry point, so
//! they prove the bound survives discovery, chain expansion, and declarative
//! merge rather than only the file module's internal loop. The sibling
//! `extends.rs` suite pins the ordinary precedence and validation cases; this
//! one owns long chains and the limit itself.
//!
//! They live in a `#[path]` submodule because `extends.rs` is held to the
//! repository's 400-line cap, matching the existing `replace_strategy` split.

use anyhow::{Result, anyhow, ensure};
use ortho_config::{MAX_EXTENDS_DEPTH, MapEnv, OrthoConfig, OrthoError};
use rstest::rstest;
use serde::{Deserialize, Serialize};

use crate::extends_chain::{
    ENTRY_FILE, close_loop_at_root, expected_tags, leaf_level, write_chain,
};
use crate::extends_fixture::ConfigFixture;

#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
struct ChainCfg {
    /// Appended across the chain, so its order is the layer order.
    #[serde(default)]
    tags: Vec<String>,
    /// Replaced by each later layer, so the leaf's value must win.
    level: Option<u64>,
}

/// A legal chain loads with its layers ancestor-first and its leaf winning.
///
/// The cases run from a two-file chain up to [`MAX_EXTENDS_DEPTH`], so the
/// boundary and ordinary long chains share one expectation table: the last
/// position is the entry file and every earlier position is `link_<index>`.
#[rstest]
#[case(2)]
#[case(8)]
#[case(32)]
#[case(MAX_EXTENDS_DEPTH)]
fn chains_up_to_the_limit_load_ancestor_first(#[case] depth: usize) -> Result<()> {
    let fixture = ConfigFixture::new()?;
    write_chain(&fixture, depth)?;
    let cfg: ChainCfg = fixture
        .load(["prog"], MapEnv::new())
        .map_err(|err| anyhow!(err))?;
    ensure!(
        cfg.tags == expected_tags(depth),
        "unexpected layer order for a {depth}-file chain: {:?}",
        cfg.tags
    );
    ensure!(
        cfg.level == Some(leaf_level(depth)?),
        "the leaf must win level for a {depth}-file chain; got {:?}",
        cfg.level
    );
    Ok(())
}

/// One file past the limit is refused with the dedicated error.
#[test]
fn chain_beyond_the_limit_is_refused() -> Result<()> {
    let fixture = ConfigFixture::new()?;
    write_chain(&fixture, MAX_EXTENDS_DEPTH + 1)?;
    let err = match fixture.load::<ChainCfg, _, _>(["prog"], MapEnv::new()) {
        Ok(cfg) => return Err(anyhow!("expected a depth error, got {cfg:?}")),
        Err(err) => err,
    };
    let OrthoError::ExtendsDepthExceeded { limit, chain } = err.as_ref() else {
        return Err(anyhow!("expected ExtendsDepthExceeded, received {err:?}"));
    };
    ensure!(
        *limit == MAX_EXTENDS_DEPTH,
        "unexpected limit {limit}; expected {MAX_EXTENDS_DEPTH}"
    );
    ensure!(
        chain.contains("link_0.toml"),
        "the chain should reach the root ancestor: {chain}"
    );
    ensure!(
        chain.contains(ENTRY_FILE),
        "the chain should name the entry file: {chain}"
    );
    Ok(())
}

/// A loop closed at the deepest admitted file is still reported as a cycle.
///
/// The chain is exactly at the limit, so the repeated path arrives when the
/// depth check would also fire. The diagnosis must be a loop, not a size
/// problem: a user with a genuine cycle should be told to break the loop.
#[test]
fn cycle_near_the_limit_is_still_a_cycle() -> Result<()> {
    let fixture = ConfigFixture::new()?;
    write_chain(&fixture, MAX_EXTENDS_DEPTH)?;
    close_loop_at_root(&fixture)?;
    let err = match fixture.load::<ChainCfg, _, _>(["prog"], MapEnv::new()) {
        Ok(cfg) => return Err(anyhow!("expected a cyclic extends error, got {cfg:?}")),
        Err(err) => err,
    };
    ensure!(
        matches!(&*err, OrthoError::CyclicExtends { .. }),
        "a near-limit cycle must not be reported as a depth violation: {err:?}"
    );
    Ok(())
}
