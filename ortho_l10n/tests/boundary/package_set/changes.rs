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

    use super::{NAMED_CHANGES, SUMMARIZED_KINDS, describe_changes, summarize_by_pattern};
    use anyhow::{Result, ensure};
    use proptest::collection::btree_map;
    use proptest::prelude::*;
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

    /// A path shaped like those `cargo package` reports.
    fn package_path() -> impl Strategy<Value = String> {
        prop_oneof![
            ("[a-z]{1,4}", "[a-z]{1,4}", "[a-z]{1,3}").prop_map(
                |(directory, file, extension)| format!("{directory}/{file}.{extension}"),
            ),
            ("[a-z]{1,4}", "[a-z]{1,4}")
                .prop_map(|(directory, file)| format!("{directory}/{file}")),
        ]
    }

    /// The display shape of one [`describe_changes`] result.
    struct Summary {
        /// Paths named before the remainder.
        named: usize,
        /// Changes counted in the `and N more` remainder.
        remaining: usize,
        /// Counts and names of the summarized kinds.
        kinds: Vec<(usize, String)>,
    }

    /// Parse the documented display into its named count, remainder count and
    /// kind rows. Paths generated here contain neither the separator nor a
    /// semicolon, so the split is unambiguous.
    fn parse_summary(described: &str) -> Option<Summary> {
        let (named_part, remainder) = described
            .split_once(", and ")
            .map_or((described, None), |(named, rest)| (named, Some(rest)));
        let named = if named_part.is_empty() {
            0
        } else {
            named_part.split(", ").count()
        };
        let Some(rest) = remainder else {
            return Some(Summary {
                named,
                remaining: 0,
                kinds: Vec::new(),
            });
        };
        let (count_text, summary) = rest.split_once(" more: ")?;
        let remaining = count_text.parse().ok()?;
        let kinds = summary
            .split("; ")
            .map(|row| {
                let (count, kind) = row.split_once(" x ")?;
                Some((count.parse().ok()?, kind.to_owned()))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Summary {
            named,
            remaining,
            kinds,
        })
    }

    /// One generated kind group: a verb, a pattern and how many changes made
    /// it. A group with no extension exercises the extensionless summary.
    #[derive(Clone, Debug)]
    struct Group {
        /// The change verb.
        verb: &'static str,
        /// The file's directory.
        directory: String,
        /// The optional extension.
        extension: Option<String>,
        /// How many paths belong to this group.
        count: usize,
    }

    /// Generate summary groups, including a frequent kind whose name sorts
    /// after a less frequent one so a name-only sort cannot pass.
    fn group() -> impl Strategy<Value = Group> {
        (
            prop::sample::select(&["added", "changed", "removed"]),
            "[a-z]{1,3}",
            prop::option::of("[a-z]{1,3}"),
            1usize..=4,
        )
            .prop_map(|(verb, directory, extension, count)| {
                let extensionless = extension.is_none();
                Group {
                    verb,
                    directory,
                    extension,
                    // An extensionless remainder keeps its full path as its kind,
                    // so each such path is a kind of its own.
                    count: if extensionless { 1 } else { count },
                }
            })
    }

    /// Build one group's expected kind name and paths.
    fn expand_group(group: &Group, index: usize) -> (String, Vec<String>) {
        let directory = format!("{}-{index}", group.directory);
        let pattern = group.extension.as_ref().map_or_else(
            || format!("{directory}/file-0"),
            |extension| format!("{directory}/*.{extension}"),
        );
        let paths = (0..group.count)
            .map(|file| {
                group.extension.as_ref().map_or_else(
                    || format!("{directory}/file-{file}"),
                    |extension| format!("{directory}/file-{file}.{extension}"),
                )
            })
            .collect();
        (format!("{} {pattern}", group.verb), paths)
    }

    proptest! {
        /// Summarizing the remainder caps at five kinds and orders them by
        /// count then kind name, whichever name the most frequent kind has.
        #[test]
        fn summary_kinds_are_capped_and_sorted_by_count_then_name(
            mut extra in prop::collection::vec(group(), 0..=6),
        ) {
            let mut groups = vec![
                Group { verb: "added", directory: "z".to_owned(), extension: Some("txt".to_owned()), count: 3 },
                Group { verb: "added", directory: "a".to_owned(), extension: Some("txt".to_owned()), count: 1 },
            ];
            groups.append(&mut extra);
            let mut changes = Vec::new();
            let mut expected_counts: BTreeMap<String, usize> = BTreeMap::new();
            for (index, group) in groups.iter().enumerate() {
                let (kind, paths) = expand_group(group, index);
                *expected_counts.entry(kind).or_default() += paths.len();
                for path in paths {
                    changes.push((group.verb, path));
                }
            }
            let borrowed: Vec<(&str, &str)> = changes
                .iter()
                .map(|(verb, path)| (*verb, path.as_str()))
                .collect();
            let summary = summarize_by_pattern(&borrowed);
            let mut expected: Vec<(usize, String)> = expected_counts
                .into_iter()
                .map(|(kind, count)| (count, kind))
                .collect();
            expected.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
            let expected_summary = expected
                .iter()
                .take(SUMMARIZED_KINDS)
                .map(|(count, kind)| format!("{count} x {kind}"))
                .collect::<Vec<_>>()
                .join("; ");
            prop_assert_eq!(summary, expected_summary);
        }

        /// Named paths and the reported remainder always account for every
        /// change, and the summary is deterministic for the same maps.
        #[test]
        fn summaries_are_bounded_complete_and_deterministic(
            recorded in btree_map(package_path(), "[ab]", 0..=24),
            current in btree_map(package_path(), "[ab]", 0..=24),
        ) {
            let total = current
                .iter()
                .filter(|(path, digest)| {
                    recorded.get(*path).is_none_or(|before| before != *digest)
                })
                .count()
                + recorded
                    .keys()
                    .filter(|path| !current.contains_key(*path))
                    .count();
            let described = describe_changes(&recorded, &current);
            prop_assert_eq!(
                described.clone(),
                describe_changes(&recorded, &current),
                "the same maps must produce the same summary",
            );
            if total == 0 {
                prop_assert!(
                    described.is_empty(),
                    "no changes must describe nothing: {described}",
                );
            } else {
                let summary = parse_summary(&described)
                    .expect("describe_changes uses its documented display shape");
                prop_assert_eq!(summary.named, total.min(NAMED_CHANGES));
                prop_assert_eq!(summary.named + summary.remaining, total);
                prop_assert!(summary.kinds.len() <= SUMMARIZED_KINDS);
                for pair in summary.kinds.windows(2) {
                    let (left_count, left_kind) =
                        pair.first().expect("a window has two rows");
                    let (right_count, right_kind) =
                        pair.get(1).expect("a window has two rows");
                    prop_assert!(
                        left_count > right_count
                            || (left_count == right_count && left_kind <= right_kind),
                        "summary kinds must sort by count then name: {:?}",
                        summary.kinds,
                    );
                }
            }
        }
    }
}
