//! Tests for the canonical vocabulary defaults.

use super::global_options::{off_policy_flag_replacement, off_policy_verb_replacement};
use super::*;
use rstest::rstest;

#[rstest]
#[case("get")]
#[case("list")]
#[case("create")]
#[case("update")]
#[case("delete")]
#[case("jobs")]
#[case("profile")]
#[case("feedback")]
fn canonical_verb_is_a_member(#[case] verb: &str) {
    assert!(is_canonical_verb(verb));
}

#[rstest]
#[case("info")]
#[case("ls")]
#[case("apply")]
fn non_canonical_verb_is_not_a_member(#[case] verb: &str) {
    assert!(!is_canonical_verb(verb));
}

#[rstest]
#[case("--json")]
#[case("--no-input")]
#[case("--force")]
#[case("--dry-run")]
#[case("--limit")]
#[case("--cursor")]
#[case("--wait")]
#[case("--profile")]
#[case("--deliver")]
fn canonical_flag_is_a_member(#[case] flag: &str) {
    assert!(is_canonical_flag(flag), "expected {flag} to be canonical");
}

#[rstest]
#[case("--format")]
#[case("--output")]
#[case("--skip-confirmations")]
fn non_canonical_flag_is_not_a_member(#[case] flag: &str) {
    assert!(
        !is_canonical_flag(flag),
        "expected {flag} not to be canonical"
    );
}

#[rstest]
#[case("json", true)]
#[case("--json", true)]
#[case("format", false)]
#[case("--format", false)]
fn flag_membership_accepts_optional_prefix(#[case] flag: &str, #[case] expected: bool) {
    assert_eq!(is_canonical_flag(flag), expected);
}

#[rstest]
#[case("--format", Some("json"), Some("--json"))]
#[case("--format", Some("Json"), Some("--json"))]
#[case("--format", Some("JSON"), Some("--json"))]
#[case("--output", Some("json"), Some("--json"))]
#[case("--output", Some("jSoN"), Some("--json"))]
#[case("format", Some("json"), Some("--json"))]
#[case("--format", Some("yaml"), None)]
#[case("--format", Some("compact"), None)]
#[case("--format", Some("text"), None)]
#[case("--output", Some("text"), None)]
#[case("--format", None, None)]
#[case("--skip-confirmations", None, Some("--force"))]
#[case("--skip-confirmations", Some("json"), Some("--force"))]
#[case("--json", Some("json"), None)]
#[case("--force", None, None)]
fn off_policy_flag_table_rows(
    #[case] name: &str,
    #[case] value: Option<&str>,
    #[case] expected: Option<&str>,
) {
    use crate::policy::vocabulary::global_options::off_policy_flag_replacement;

    assert_eq!(
        off_policy_flag_replacement(name, value),
        expected,
        "off_policy_flag_replacement({name:?}, {value:?}) must be {expected:?}"
    );
}

#[rstest]
fn every_table_replacement_is_canonical() {
    // The domain is finite, so this enumerates it rather than sampling it.
    for verb in ["info", "ls", "apply", "get"] {
        assert_verb_replacement_is_canonical(verb);
    }
    for (name, value) in FLAG_PROBES {
        assert_flag_replacement_is_canonical(name, *value);
    }
}

/// The flag spellings and values the finite off-policy table is enumerated over.
const FLAG_PROBES: &[(&str, Option<&str>)] = &[
    ("--format", None),
    ("--format", Some("json")),
    ("--format", Some("Json")),
    ("--format", Some("text")),
    ("--format", Some("yaml")),
    ("--output", None),
    ("--output", Some("json")),
    ("--output", Some("text")),
    ("--skip-confirmations", None),
    ("--json", Some("json")),
];

/// Asserts that a verb's replacement, when there is one, is canonical.
fn assert_verb_replacement_is_canonical(verb: &str) {
    let replacement = off_policy_verb_replacement(verb);
    assert!(
        replacement.is_none_or(is_canonical_verb),
        "verb replacement {replacement:?} for `{verb}` must be canonical or absent"
    );
}

/// Asserts that a flag's replacement, when there is one, is canonical.
fn assert_flag_replacement_is_canonical(name: &str, value: Option<&str>) {
    let replacement = off_policy_flag_replacement(name, value);
    assert!(
        replacement.is_none_or(is_canonical_flag),
        "flag replacement {replacement:?} for `{name}` with {value:?} must be canonical or absent"
    );
}

#[rstest]
fn no_table_spelling_is_a_glossary_name_or_near_miss() {
    use crate::policy::vocabulary::global_options::{concept_for_long_name, near_miss_concept};

    // Contract C11: the vocabulary and glossary groups must never report the
    // same input, so no off-policy spelling may be a glossary canonical name or
    // near miss. Both groups read the shared tables, and this pins them.
    for spelling in ["--format", "--output", "--skip-confirmations"] {
        assert!(
            concept_for_long_name(spelling).is_none(),
            "`{spelling}` must not be a glossary canonical name"
        );
        assert!(
            near_miss_concept(spelling).is_none(),
            "`{spelling}` must not be a glossary near miss"
        );
    }
}

#[rstest]
fn no_replacement_is_plain_for_a_text_value() {
    use crate::policy::vocabulary::global_options::off_policy_flag_replacement;

    // The design names only `json`; `--plain` is a deliberate refusal, not a
    // replacement for `--format text`.
    for name in ["--format", "--output", "format", "output"] {
        for value in ["text", "Text", "TEXT"] {
            assert_eq!(
                off_policy_flag_replacement(name, Some(value)),
                None,
                "`{name} {value}` must have no replacement"
            );
        }
    }
}
