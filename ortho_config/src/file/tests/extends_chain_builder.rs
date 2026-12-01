//! Loop-based builders for generated `extends` chains.
//!
//! The chain builder lives apart from the cases that use it because the
//! boundary suite is otherwise a long file: the builder is reusable setup, not
//! an assertion, and the repository caps a source file at 400 lines.
//!
//! Only TOML is wired, matching the existing extends suites. The shape is
//! format-aware enough to extend later: a caller names the file suffix and the
//! body template, so a YAML or JSON5 variant is an added function rather than
//! a rewrite.

use super::super::loader::MAX_EXTENDS_DEPTH;
use anyhow::{Result, ensure};
use cap_std::fs::Dir;
use std::path::Path;

/// The file a generated chain is loaded through.
pub(super) const ENTRY_FILE: &str = "config.toml";

/// Name a link file inside a generated chain.
fn link_name(index: usize) -> String {
    format!("link_{index}.toml")
}

/// Write a `depth`-file TOML chain whose leaf is [`ENTRY_FILE`].
///
/// `link_0` is the root ancestor; each later link extends the one before it,
/// and the entry file extends the last link. Every file also carries
/// `level = <index>` so a test can tell the layers apart without reading
/// paths. A `depth` of one writes only the entry file.
pub(super) fn write_chain(dir: &Dir, depth: usize) -> Result<()> {
    ensure!(depth >= 1, "a chain must contain at least the entry file");
    for index in 0..depth - 1 {
        let body = if index == 0 {
            format!("level = {index}\n")
        } else {
            format!("level = {index}\nextends = \"{}\"\n", link_name(index - 1))
        };
        dir.write(link_name(index), body.as_bytes())?;
    }
    let entry = if depth <= 1 {
        String::from("level = 0\n")
    } else {
        format!(
            "level = {}\nextends = \"{}\"\n",
            depth - 1,
            link_name(depth - 2)
        )
    };
    dir.write(ENTRY_FILE, entry.as_bytes())?;
    Ok(())
}

/// Make the root ancestor extend `ENTRY_FILE`, closing a loop.
///
/// Used after [`write_chain`] to turn a legal chain into a cycle whose closing
/// edge lands at the deepest admitted file.
pub(super) fn close_loop_at_root(dir: &Dir) -> Result<()> {
    dir.write(
        link_name(0),
        format!("level = 0\nextends = \"{ENTRY_FILE}\"\n").as_bytes(),
    )?;
    Ok(())
}

/// The deepest `level` value a legal chain of `depth` files carries.
pub(super) fn leaf_level(depth: usize) -> u64 {
    u64::try_from(depth).expect("chain depth fits in u64") - 1
}

/// The chain depth [`write_chain`] must be given to build one file too many.
pub(super) fn beyond_limit() -> usize {
    MAX_EXTENDS_DEPTH + 1
}

/// A chain depth far past the limit, for a non-borderline rejection case.
pub(super) fn far_beyond_limit() -> usize {
    MAX_EXTENDS_DEPTH * 2
}

/// The index of the link the walk rejects first in a `depth`-file chain.
///
/// The walk admits the entry file and then `MAX_EXTENDS_DEPTH - 1` links; the
/// next link it would admit is the rejected one. For a chain one past the
/// limit that is `link_0`; a deeper chain rejects a higher-numbered link.
pub(super) fn first_rejected_link(depth: usize) -> usize {
    depth - 1 - MAX_EXTENDS_DEPTH
}

/// Name the link file at `index` in a generated chain.
pub(super) fn link_file(index: usize) -> String {
    link_name(index)
}

/// Present a canonical path as its file name for order assertions.
pub(super) fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}
