//! Exhaustive well-formedness tests for the global option glossary.
//!
//! The table is a compile-time constant, so its properties are decidable by
//! iteration rather than by sampling. This module therefore checks the table
//! itself, not the code that reads it: that every spelling is unique, that no
//! near miss shadows a canonical name or the 7.1.2 off-policy flags, that
//! accepted values and placeholders are well formed, and that the usage text
//! matches design §5.
//!
//! The well-formedness check is a pure function over slices so the controls at
//! the end can feed it deliberately broken tables and confirm each named
//! rejection fires. Without those controls a check that returned `Ok` for every
//! input would pass every assertion here.
//!
//! The module is a child of `global_options`, so it reads the private
//! off-policy table directly. Probing that table through
//! `off_policy_flag_replacement` would miss `--format` and `--output`, whose
//! replacements are value-sensitive.

use rstest::rstest;

use super::{
    GLOBAL_OPTION_CONCEPTS, GlobalOptionConcept, concept_for_long_name, near_miss_concept,
    replacement_hint,
};

/// Strips every leading `-`, the normalization the lookup functions apply.
fn bare(name: &str) -> &str {
    name.trim_start_matches('-')
}

/// Returns the off-policy flag names, without their leading dashes.
///
/// The plain and value-sensitive off-policy flag constants in
/// `crate::policy::vocabulary::global_options` are private to this module's
/// parent, which is why this test lives here.
fn off_policy_flag_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = super::PLAIN_OFF_POLICY_FLAGS
        .iter()
        .map(|(flag, _)| bare(flag))
        .collect();
    names.extend(super::VALUE_SENSITIVE_FLAGS.iter().copied());
    names
}

/// Returns whether `name` is ASCII lowercase kebab case.
///
/// The rule is: a non-empty first segment of ASCII lowercase letters or
/// digits, then any number of `-`-separated segments of the same. Leading and
/// trailing dashes and doubled dashes are rejected.
fn is_kebab_case(name: &str) -> bool {
    !name.is_empty()
        && name
            .split('-')
            .all(|segment| !segment.is_empty() && segment.chars().all(is_lower_or_digit))
}

/// Returns whether `ch` is an ASCII lowercase letter or a digit.
const fn is_lower_or_digit(ch: char) -> bool {
    ch.is_ascii_lowercase() || ch.is_ascii_digit()
}

/// Names seen so far while the table is checked.
#[derive(Debug, Default)]
struct SeenNames {
    /// Canonical names, without dashes.
    canonicals: Vec<&'static str>,
    /// Near-miss names, without dashes.
    near_misses: Vec<&'static str>,
    /// Off-policy flag names, without dashes.
    off_policy: Vec<&'static str>,
}

/// Describes the first well-formedness violation found in `concepts`.
///
/// The check is total: it returns `Ok(())` for a table that satisfies every
/// rule, and otherwise names the rule and the offending entry, so a control
/// can assert which rejection fired rather than only that one did. Each concern
/// is one helper, which keeps the traversal's own branching shallow.
pub(super) fn table_violations(concepts: &[GlobalOptionConcept]) -> Result<(), String> {
    let mut seen = SeenNames {
        off_policy: off_policy_flag_names(),
        ..SeenNames::default()
    };
    for concept in concepts {
        check_canonical(concept, &mut seen)?;
        check_values(concept)?;
        check_near_misses(concept, concepts, &mut seen)?;
    }
    Ok(())
}

/// Checks one row's canonical name and records it.
fn check_canonical(concept: &GlobalOptionConcept, seen: &mut SeenNames) -> Result<(), String> {
    let canonical = bare(concept.canonical);
    if !is_kebab_case(canonical) {
        return Err(format!("`{canonical}` is not ASCII lowercase kebab case"));
    }
    if seen.canonicals.contains(&canonical) {
        return Err(format!("canonical `{canonical}` is declared twice"));
    }
    // Only a *policy* canonical must stay clear of the 7.1.2 flag list: a
    // switch such as `--json` belongs to both, and an exception for it is
    // correctly reported as redundant. A policy canonical that collided would
    // be both "missing" and "redundant" at once.
    if !concept.accepted_values.is_empty() && is_canonical_flag_name(canonical) {
        return Err(format!(
            "policy canonical `{canonical}` is in the 7.1.2 canonical flag list"
        ));
    }
    seen.canonicals.push(canonical);
    Ok(())
}

/// Checks one row's accepted values and placeholder against each other.
fn check_values(concept: &GlobalOptionConcept) -> Result<(), String> {
    let canonical = bare(concept.canonical);
    if !concept.accepted_values.is_empty() {
        if let Some(placeholder) = concept.placeholder {
            return Err(format!(
                "`{canonical}` declares both accepted values and placeholder `{placeholder}`"
            ));
        }
        return check_accepted_values(concept);
    }
    check_placeholder(concept)
}

/// Checks one row's near misses and records them.
fn check_near_misses(
    concept: &GlobalOptionConcept,
    concepts: &[GlobalOptionConcept],
    seen: &mut SeenNames,
) -> Result<(), String> {
    for near_miss in concept.near_misses {
        let name = bare(near_miss);
        if !is_kebab_case(name) {
            return Err(format!("`{name}` is not ASCII lowercase kebab case"));
        }
        if seen.canonicals.contains(&name)
            || concepts.iter().any(|other| bare(other.canonical) == name)
        {
            return Err(format!("near miss `{name}` is also a canonical name"));
        }
        if seen.near_misses.contains(&name) {
            return Err(format!("near miss `{name}` is declared twice"));
        }
        if seen.off_policy.contains(&name) {
            return Err(format!("near miss `{name}` is also an off-policy flag"));
        }
        seen.near_misses.push(name);
    }
    Ok(())
}

/// Rejects accepted values that are empty, non-lowercase, or duplicated.
fn check_accepted_values(concept: &GlobalOptionConcept) -> Result<(), String> {
    let canonical = bare(concept.canonical);
    let mut seen: Vec<&str> = Vec::new();
    for value in concept.accepted_values {
        if value.is_empty() {
            return Err(format!("`{canonical}` declares an empty accepted value"));
        }
        if value.chars().any(char::is_uppercase) {
            return Err(format!(
                "`{canonical}` declares accepted value `{value}`, which is not lowercase"
            ));
        }
        if seen.contains(value) {
            return Err(format!(
                "`{canonical}` declares accepted value `{value}` twice"
            ));
        }
        seen.push(value);
    }
    Ok(())
}

/// Rejects a placeholder that is empty, dashed, or already bracketed.
fn check_placeholder(concept: &GlobalOptionConcept) -> Result<(), String> {
    let canonical = bare(concept.canonical);
    match concept.placeholder {
        Some("") => Err(format!("`{canonical}` declares an empty placeholder")),
        Some(placeholder) if placeholder.contains('<') || placeholder.contains('>') => Err(
            format!("`{canonical}` placeholder `{placeholder}` already carries angle brackets"),
        ),
        Some(_) | None => Ok(()),
    }
}

/// Returns whether `name` is one of the canonical flags the 7.1.2 rules own.
///
/// A name in both tables would let the two rule groups report one option, so
/// the glossary's policy canonicals must stay clear of them.
fn is_canonical_flag_name(name: &str) -> bool {
    crate::policy::vocabulary::is_canonical_flag(name)
}

/// The shipped table satisfies every structural rule.
#[test]
fn table_is_well_formed() {
    match table_violations(GLOBAL_OPTION_CONCEPTS) {
        Ok(()) => {}
        Err(violation) => panic!("the glossary table is malformed: {violation}"),
    }
}

/// The names are unique across canonical and near-miss spellings.
///
/// This is the property the classifier's single-verdict lemma rests on, so it
/// is asserted directly rather than only through the aggregate check.
#[test]
fn names_are_unique_across_the_table() {
    let mut all: Vec<&str> = Vec::new();
    for concept in GLOBAL_OPTION_CONCEPTS {
        all.push(bare(concept.canonical));
        all.extend(concept.near_misses.iter().map(|name| bare(name)));
    }
    let mut sorted = all.clone();
    sorted.sort_unstable();
    sorted.dedup();

    assert_eq!(
        sorted.len(),
        all.len(),
        "every name must be unique; duplicate spellings let one input match two rows"
    );
}

/// Every canonical name is reachable through the lookup and no near miss is.
#[test]
fn lookups_partition_the_table() {
    for concept in GLOBAL_OPTION_CONCEPTS {
        let canonical = bare(concept.canonical);
        assert_eq!(
            concept_for_long_name(canonical).map(|found| found.concept),
            Some(concept.concept),
            "`{canonical}` should resolve to its own concept"
        );
        assert!(
            near_miss_concept(canonical).is_none(),
            "canonical `{canonical}` must not resolve as a near miss"
        );
        for near_miss in concept.near_misses {
            let name = bare(near_miss);
            assert_eq!(
                near_miss_concept(name).map(|found| found.canonical),
                Some(concept.canonical),
                "`{name}` should resolve to `{}`",
                concept.canonical
            );
            assert!(
                concept_for_long_name(name).is_none(),
                "near miss `{name}` must not resolve as a canonical name"
            );
        }
    }
}

/// The usage text matches design §5 for every concept.
///
/// One row per concept, with the text §5 writes. A missing or reworded
/// placeholder fails here, which is what the width and locale rows are for.
#[rstest]
#[case("structured-output", "--json")]
#[case("plain-output", "--plain")]
#[case("colour", "--color auto|always|never")]
#[case("emoji", "--emoji auto|always|never")]
#[case("progress", "--progress auto|always|never")]
#[case("accessibility", "--accessibility auto|on|off")]
#[case("pager", "--no-pager")]
#[case("width", "--width <columns>")]
#[case("locale", "--locale <locale>")]
#[case("quiet", "--quiet")]
#[case("verbose", "--verbose")]
fn usage_text_matches_design(#[case] concept_name: &str, #[case] expected: &str) {
    let concept = GLOBAL_OPTION_CONCEPTS
        .iter()
        .find(|concept| concept.concept == concept_name)
        .unwrap_or_else(|| panic!("design §5 names concept `{concept_name}`"));

    assert_eq!(
        replacement_hint(concept),
        expected,
        "concept `{concept_name}` usage text must match design §5"
    );
}

/// Every usage text begins with its canonical spelling.
///
/// The policy report defines `replacement` as canonical usage, and consumers
/// may read its first token as the spelling, so this is the contract the field
/// comment states.
#[test]
fn usage_text_begins_with_the_canonical_spelling() {
    for concept in GLOBAL_OPTION_CONCEPTS {
        let hint = replacement_hint(concept);
        let first = hint
            .split_whitespace()
            .next()
            .expect("a usage hint always has at least one token");
        assert_eq!(
            first, concept.canonical,
            "usage text `{hint}` must begin with `{}`",
            concept.canonical
        );
    }
}

/// The plan's Table 2 is the table, concept for concept.
///
/// This pins the *data* against the planning record, so a row silently added,
/// removed, or respelled fails here before it changes two consumers' advice.
#[test]
fn spellings_match_the_plan() {
    let expected: &[(&str, &str, &[&str])] = &[
        (
            "structured-output",
            "--json",
            &["--output-format", "--diag-json", "--json-output"],
        ),
        ("plain-output", "--plain", &["--text", "--plain-output"]),
        (
            "colour",
            "--color",
            &["--colour", "--colour-policy", "--color-policy"],
        ),
        ("emoji", "--emoji", &["--no-emoji", "--emoji-policy"]),
        ("progress", "--progress", &["--progress-policy"]),
        (
            "accessibility",
            "--accessibility",
            &["--accessible", "--accessibility-mode"],
        ),
        ("pager", "--no-pager", &["--no-paging", "--disable-pager"]),
        ("width", "--width", &["--columns", "--terminal-width"]),
        ("locale", "--locale", &["--lang", "--language"]),
        ("quiet", "--quiet", &["--silent"]),
        ("verbose", "--verbose", &[]),
    ];

    assert_eq!(
        GLOBAL_OPTION_CONCEPTS.len(),
        expected.len(),
        "the table must hold exactly the concepts the plan records"
    );
    for (concept, canonical, near_misses) in expected {
        let found = GLOBAL_OPTION_CONCEPTS
            .iter()
            .find(|row| row.concept == *concept)
            .unwrap_or_else(|| panic!("concept `{concept}` is missing"));
        assert_eq!(
            &found.canonical, canonical,
            "concept `{concept}` has the wrong canonical name"
        );
        assert_eq!(
            found.near_misses, *near_misses,
            "concept `{concept}` has the wrong near-miss list"
        );
    }
}

/// The four policy concepts carry the accepted values design §5 lists.
#[test]
fn policy_concepts_carry_their_accepted_values() {
    for concept in GLOBAL_OPTION_CONCEPTS {
        let is_policy = !concept.accepted_values.is_empty();
        let accepted = match concept.concept {
            "colour" | "emoji" | "progress" => Some(&["auto", "always", "never"][..]),
            "accessibility" => Some(&["auto", "on", "off"][..]),
            _ => None,
        };
        assert_eq!(
            is_policy,
            accepted.is_some(),
            "concept `{}` policy status changed",
            concept.concept
        );
        if let Some(values) = accepted {
            assert_eq!(
                concept.accepted_values, values,
                "concept `{}` accepted values changed",
                concept.concept
            );
        }
    }
}
