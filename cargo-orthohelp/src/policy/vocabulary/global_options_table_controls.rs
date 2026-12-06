//! Negative controls for the glossary well-formedness check.
//!
//! [`super::table_tests`] checks the shipped table. That check is only evidence
//! if it rejects a table that breaks each rule, so every control here feeds it a
//! deliberately broken table and asserts the named rejection. Without them a
//! check that returned `Ok(())` for every input would pass every assertion in
//! the sibling module.
//!
//! The control rows are built by a small macro because a row carries five
//! values and the repository caps a function at four parameters.

use super::GlobalOptionConcept;
use super::table_tests::table_violations;

// ---------------------------------------------------------------------------
// Controls: each feeds a deliberately broken table to the same check.
// ---------------------------------------------------------------------------

/// Builds a control row from positional parts.
macro_rules! row {
    ($concept:expr, $canonical:expr, $values:expr, $placeholder:expr, $near:expr) => {
        GlobalOptionConcept {
            concept: $concept,
            canonical: $canonical,
            accepted_values: $values,
            placeholder: $placeholder,
            near_misses: $near,
        }
    };
}

/// Asserts the check rejects `table` with a message containing `fragment`.
fn assert_rejected(table: &[GlobalOptionConcept], fragment: &str) {
    match table_violations(table) {
        Ok(()) => panic!("expected a rejection naming `{fragment}`"),
        Err(violation) => assert!(
            violation.contains(fragment),
            "expected a rejection naming `{fragment}`, got `{violation}`"
        ),
    }
}

/// The control rows themselves are well formed, so each rejection is caused by
/// the mutation and not by the fixture.
#[test]
fn control_baseline_is_well_formed() {
    let table = [
        row!("quiet", "--quiet", &[], None, &["--silent"]),
        row!("color", "--color", &["auto"], None, &["--colour"]),
        row!("width", "--width", &[], Some("columns"), &["--columns"]),
    ];

    assert_eq!(
        table_violations(&table),
        Ok(()),
        "the control baseline must pass the check"
    );
}

/// A canonical name declared twice is rejected.
#[test]
fn duplicate_canonical_is_rejected() {
    let table = [
        row!("quiet", "--quiet", &[], None, &[]),
        row!("loud", "--quiet", &[], None, &[]),
    ];

    assert_rejected(&table, "declared twice");
}

/// A near miss that is also a canonical name is rejected.
#[test]
fn near_miss_shadowing_a_canonical_is_rejected() {
    let table = [
        row!("quiet", "--quiet", &[], None, &[]),
        row!("color", "--color", &["auto"], None, &["--quiet"]),
    ];

    assert_rejected(&table, "is also a canonical name");
}

/// An overlap on `--format` specifically is rejected.
///
/// `--format` has a value-sensitive replacement, so a check that probed the
/// public lookup with `None` would miss this row.
#[test]
fn off_policy_overlap_on_format_is_rejected() {
    let table = [row!("colour", "--color", &["auto"], None, &["--format"])];

    assert_rejected(&table, "is also an off-policy flag");
}

/// An uppercase accepted value is rejected.
#[test]
fn uppercase_accepted_value_is_rejected() {
    let table = [row!("color", "--color", &["Auto"], None, &[])];

    assert_rejected(&table, "which is not lowercase");
}

/// An empty placeholder is rejected.
#[test]
fn empty_placeholder_is_rejected() {
    let table = [row!("width", "--width", &[], Some(""), &[])];

    assert_rejected(&table, "empty placeholder");
}

/// A row that declares both values and a placeholder is rejected.
#[test]
fn values_and_placeholder_together_are_rejected() {
    let table = [row!("width", "--width", &["auto"], Some("columns"), &[])];

    assert_rejected(&table, "both accepted values and placeholder");
}

/// A spelling that is not lowercase kebab case is rejected.
#[test]
fn non_kebab_spelling_is_rejected() {
    let table = [row!("color", "--Color", &[], None, &[])];

    assert_rejected(&table, "not ASCII lowercase kebab case");
}

/// A canonical name the 7.1.2 flag rules own is rejected.
#[test]
fn canonical_flag_overlap_is_rejected() {
    let table = [row!("force", "--force", &["auto"], None, &[])];

    assert_rejected(&table, "7.1.2 canonical flag list");
}
