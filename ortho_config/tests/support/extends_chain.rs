//! Builds long TOML `extends` chains for inheritance tests.
//!
//! The builder is loop-based and writes through [`ConfigFixture`]'s directory
//! capability, so a test can request a chain of any depth without a hand
//! written file per link. Only TOML is wired, matching the existing extends
//! suites; a later YAML or JSON5 variant is an added body function rather than
//! a rewrite of the traversal.
//!
//! Every file carries `tags = ["link-<index>"]` and `level = <index>`, which
//! lets a test prove both layer order (through the append strategy) and
//! child-over-parent precedence without reading paths.

use std::fmt::Write as _;

use anyhow::{Context, Result, ensure};
use camino::Utf8PathBuf;

use super::extends_fixture::ConfigFixture;

/// The file the fixture loader selects as the chain's entry point.
pub const ENTRY_FILE: &str = ".config.toml";

/// Name a link file inside a generated chain.
fn link_name(index: usize) -> String {
    format!("link_{index}.toml")
}

/// Write a `depth`-file chain and return the entry path.
///
/// `link_0` is the root ancestor; each later link extends the one before it,
/// and the entry file extends the last link. A `depth` of one writes only the
/// entry file.
pub fn write_chain(fixture: &ConfigFixture, depth: usize) -> Result<Utf8PathBuf> {
    ensure!(depth >= 1, "a chain must contain at least the entry file");
    for index in 0..depth - 1 {
        let mut body = format!("tags = [\"link-{index}\"]\nlevel = {index}\n");
        if index > 0 {
            writeln!(body, "extends = \"{}\"", link_name(index - 1))?;
        }
        fixture.create_file(link_name(index), &body)?;
    }
    let entry = depth - 1;
    let mut body = format!("tags = [\"link-{entry}\"]\nlevel = {entry}\n");
    if entry > 0 {
        writeln!(body, "extends = \"{}\"", link_name(entry - 1))?;
    }
    fixture.create_file(ENTRY_FILE, &body)?;
    Ok(fixture.path(ENTRY_FILE))
}

/// Make the root ancestor extend [`ENTRY_FILE`], closing a chain into a loop.
///
/// Used after [`write_chain`] to place the closing edge at the deepest
/// admitted file, where a depth check and a cycle check would both apply.
pub fn close_loop_at_root(fixture: &ConfigFixture) -> Result<()> {
    fixture.create_file(
        link_name(0),
        &format!("tags = [\"link-0\"]\nlevel = 0\nextends = \"{ENTRY_FILE}\"\n"),
    )
}

/// The `tags` a legal chain of `depth` files merges to, ancestor-first.
pub fn expected_tags(depth: usize) -> Vec<String> {
    (0..depth).map(|index| format!("link-{index}")).collect()
}

/// The `level` a legal chain of `depth` files resolves to, the leaf winning.
///
/// # Errors
///
/// Returns an error only on a target where `usize` is wider than `u64`.
pub fn leaf_level(depth: usize) -> Result<u64> {
    let wide = u64::try_from(depth).context("chain depth must fit in u64")?;
    Ok(wide.saturating_sub(1))
}
