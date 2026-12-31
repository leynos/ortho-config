//! Naming what changed between a record and the tree it describes.

use camino::Utf8Path;
use std::collections::BTreeMap;

/// How many changed paths a stale-record message names before it summarizes.
const NAMED_CHANGES: usize = 8;

/// Say which files differ between a record and the sources now, or nothing.
///
/// A stale record is only useful if it says what made it stale: a source the
/// developer edited, and a file some other process left in a packaged member,
/// call for different fixes.
pub(super) fn describe_changes(
    recorded: &BTreeMap<String, String>,
    current: &BTreeMap<String, String>,
) -> String {
    let mut changes: Vec<(&str, &str)> = Vec::new();
    for (path, digest) in current {
        match recorded.get(path) {
            None => changes.push(("added", path)),
            Some(before) if before != digest => changes.push(("changed", path)),
            Some(_unchanged) => {}
        }
    }
    changes.extend(
        recorded
            .keys()
            .filter(|path| !current.contains_key(*path))
            .map(|path| ("removed", path.as_str())),
    );
    let (named, rest) = changes.split_at(changes.len().min(NAMED_CHANGES));
    let mut parts: Vec<String> = named
        .iter()
        .map(|(verb, path)| format!("{verb} {path}"))
        .collect();
    if !rest.is_empty() {
        parts.push(format!(
            "and {} more: {}",
            rest.len(),
            summarize_by_pattern(rest)
        ));
    }
    parts.join(", ")
}

/// How many kinds of change the summary of the unnamed ones lists.
const SUMMARIZED_KINDS: usize = 5;

/// Count `changes` by what they did and where, as `3 x added dir/*.ext`.
///
/// A stale record caused by a process that wrote hundreds of files names its
/// cause once rather than eight paths of it.
fn summarize_by_pattern(changes: &[(&str, &str)]) -> String {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (verb, path) in changes {
        let location = Utf8Path::new(path);
        let directory = location.parent().map_or("", Utf8Path::as_str);
        let pattern = location.extension().map_or_else(
            || (*path).to_owned(),
            |extension| format!("{directory}/*.{extension}"),
        );
        *counts.entry(format!("{verb} {pattern}")).or_default() += 1;
    }
    let mut kinds: Vec<(usize, String)> = counts.into_iter().map(|(kind, n)| (n, kind)).collect();
    kinds.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
    kinds
        .iter()
        .take(SUMMARIZED_KINDS)
        .map(|(count, kind)| format!("{count} x {kind}"))
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests {
    //! Which changes are named, and how the remainder is summarized.

    use super::describe_changes;
    use anyhow::{Result, ensure};
    use std::collections::BTreeMap;

    /// Build a digest map from `(path, digest)` pairs.
    fn digests(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(path, digest)| ((*path).to_owned(), (*digest).to_owned()))
            .collect()
    }

    /// Unchanged paths are omitted; added, changed and removed paths are named.
    #[test]
    fn changed_paths_are_named_with_their_verb() -> Result<()> {
        let recorded = digests(&[
            ("unchanged", "same"),
            ("changed", "before"),
            ("removed", "gone"),
        ]);
        let current = digests(&[
            ("added", "new"),
            ("changed", "after"),
            ("unchanged", "same"),
        ]);
        let described = describe_changes(&recorded, &current);
        ensure!(
            described == "added added, changed changed, removed removed",
            "unexpected change description: {described}",
        );
        Ok(())
    }

    /// A long list caps the summary at five kinds, ordered by count then name.
    #[test]
    fn a_long_list_summarizes_at_most_five_kinds_deterministically() -> Result<()> {
        let mut current = BTreeMap::new();
        for index in 0..8 {
            current.insert(format!("00-named/file-{index}.txt"), String::from("new"));
        }
        for path in [
            "a-rare/one.txt",
            "b-extensionless/README",
            "c-1/one.txt",
            "c-2/one.txt",
            "d-1/one.txt",
            "z-many/one.txt",
            "z-many/two.txt",
        ] {
            current.insert(String::from(path), String::from("new"));
        }
        let described = describe_changes(&BTreeMap::new(), &current);
        let named = (0..8)
            .map(|index| format!("added 00-named/file-{index}.txt"))
            .collect::<Vec<_>>()
            .join(", ");
        let expected = format!(
            "{named}, and 7 more: 2 x added z-many/*.txt; \
             1 x added a-rare/*.txt; 1 x added b-extensionless/README; \
             1 x added c-1/*.txt; 1 x added c-2/*.txt"
        );
        ensure!(
            described == expected,
            "unexpected bounded summary:\nexpected: {expected}\nactual:   {described}",
        );
        Ok(())
    }
}
