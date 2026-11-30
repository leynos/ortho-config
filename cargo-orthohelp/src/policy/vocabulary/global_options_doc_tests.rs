//! Agreement test between the glossary and the users' guide.
//!
//! The users' guide publishes a glossary table so an author can read the
//! canonical usage without importing the crate. That table is documentation, so
//! nothing stops it drifting from the shipped constant — except this test,
//! which reads the guide, extracts the table under "Lint global option names",
//! and compares every row with [`GLOBAL_OPTION_CONCEPTS`] and
//! [`replacement_hint`].
//!
//! The test reads a tracked file rather than a fixture, because the drift it
//! guards against is exactly a change to the prose. It is a child of
//! `global_options`, so it can also see the table's private spellings.

use super::{GLOBAL_OPTION_CONCEPTS, replacement_hint};

/// The heading the glossary table lives under.
const HEADING: &str = "## Lint global option names";

/// Placeholder for an escaped pipe while a row is split into cells.
const PIPE: &str = "\u{1}";

/// One parsed table row: the canonical usage and the near-miss spellings.
#[derive(Debug, PartialEq, Eq)]
struct GuideRow {
    /// Usage text as the guide publishes it, with escaped pipes restored.
    usage: String,
    /// Near-miss spellings as the guide publishes them.
    near_misses: Vec<String>,
}

/// Returns the guide's glossary rows, in document order.
fn guide_rows(guide: &str) -> Vec<GuideRow> {
    let mut rows = Vec::new();
    let mut in_section = false;
    for line in guide.lines() {
        if line.starts_with("## ") {
            in_section = line.starts_with(HEADING);
            continue;
        }
        if !in_section || !line.starts_with('|') {
            continue;
        }
        if line.starts_with("| Concept") || line.starts_with("| ---") {
            continue;
        }
        if let Some(row) = parse_row(line) {
            rows.push(row);
        }
    }
    rows
}

/// Parses one Markdown table row into its usage and near-miss columns.
fn parse_row(line: &str) -> Option<GuideRow> {
    let cells = split_cells(line);
    // Concept, canonical usage, near misses.
    let usage = cells.get(1)?.replace(['`', '\\'], "");
    let near_misses = cells.get(2)?;
    Some(GuideRow {
        usage,
        near_misses: near_miss_spellings(near_misses),
    })
}

/// Splits a Markdown table row on unescaped pipes.
fn split_cells(line: &str) -> Vec<String> {
    let protected = line.replace("\\|", PIPE);
    let trimmed = protected.trim_matches('|');
    trimmed
        .split('|')
        .map(|cell| cell.trim().replace(PIPE, "|"))
        .collect()
}

/// Extracts the near-miss spellings from the third column.
///
/// The column may add prose after a semicolon, such as "boolean `--progress`"
/// noting a second near-miss form. Only the first segment lists spellings, and
/// a cell reading `none` lists none.
fn near_miss_spellings(cell: &str) -> Vec<String> {
    let first = cell.split(';').next().unwrap_or(cell);
    if first.trim() == "none" {
        return Vec::new();
    }
    first
        .split("`, `")
        .filter_map(|token| {
            let trimmed = token.trim().trim_matches('`');
            trimmed.starts_with("--").then(|| trimmed.to_owned())
        })
        .collect()
}

/// The guide's table is exactly the shipped table.
#[test]
fn users_guide_matches_table() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/users-guide.md");
    let guide = std::fs::read_to_string(path).expect("the users' guide should be readable");
    let rows = guide_rows(&guide);

    assert_eq!(
        rows.len(),
        GLOBAL_OPTION_CONCEPTS.len(),
        "the guide's glossary table should have one row per concept"
    );
    for (index, concept) in GLOBAL_OPTION_CONCEPTS.iter().enumerate() {
        let row = rows
            .get(index)
            .unwrap_or_else(|| panic!("the guide should publish a row for `{}`", concept.concept));
        assert_eq!(
            row.usage,
            replacement_hint(concept),
            "the guide's usage text for `{}` must match the table",
            concept.concept
        );
        assert_eq!(
            row.near_misses, concept.near_misses,
            "the guide's near misses for `{}` must match the table",
            concept.concept
        );
    }
}

/// The parser recognises the shipped table, so the agreement test is not
/// vacuous.
#[test]
fn the_parser_reads_the_published_table() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/users-guide.md");
    let guide = std::fs::read_to_string(path).expect("the users' guide should be readable");
    let rows = guide_rows(&guide);

    let colour = rows
        .iter()
        .find(|row| row.usage.starts_with("--color "))
        .expect("the guide should publish the colour row");
    assert_eq!(
        colour.usage, "--color auto|always|never",
        "escaped pipes should be restored to plain pipes"
    );
    assert_eq!(
        colour.near_misses,
        ["--colour", "--colour-policy", "--color-policy"],
        "the colour row's near misses should be read in order"
    );
    let verbose = rows
        .iter()
        .find(|row| row.usage == "--verbose")
        .expect("the guide should publish the verbose row");
    assert!(
        verbose.near_misses.is_empty(),
        "`none` should read as no near misses"
    );
}
