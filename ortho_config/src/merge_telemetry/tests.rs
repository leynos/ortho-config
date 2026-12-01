//! Telemetry vocabulary checks for terminal loading decisions.
//!
//! Split from `merge_telemetry/mod.rs` so the module stays within the
//! repository's 400-line code file ceiling.

use super::{
    CATEGORY_INVALID_NESTING, CATEGORY_MISSING_REQUIRED_VALUES, CATEGORY_OPAQUE_KEY_TRANSFORM,
    CATEGORY_PROFILE, CATEGORY_VALUE_PARSER, CsvEnvFailure, error_category,
};
use crate::{ConfigPath, MissingRequiredValue, MissingRequiredValues, OrthoError};
use rstest::rstest;

/// Every collection failure cause maps onto exactly one closed category.
///
/// The enum is the only way to introduce a `csv_env` category, so this
/// table is the whole vocabulary; a new variant cannot reach telemetry
/// without an entry here.
#[rstest]
#[case(CsvEnvFailure::OpaqueKeyTransform, CATEGORY_OPAQUE_KEY_TRANSFORM)]
#[case(CsvEnvFailure::InvalidNesting, CATEGORY_INVALID_NESTING)]
#[case(CsvEnvFailure::ValueParser, CATEGORY_VALUE_PARSER)]
fn csv_env_causes_map_to_their_own_categories(
    #[case] cause: CsvEnvFailure,
    #[case] expected: &str,
) {
    assert_eq!(
        cause.category(),
        expected,
        "cause {cause:?} must map to its documented category"
    );
}

/// The three failure categories are distinct dashboard contract values.
#[test]
fn csv_env_categories_are_distinct() {
    let categories = [
        CsvEnvFailure::OpaqueKeyTransform.category(),
        CsvEnvFailure::InvalidNesting.category(),
        CsvEnvFailure::ValueParser.category(),
    ];
    assert_eq!(
        categories.len(),
        categories
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        "aggregating two causes under one label would hide the failure origin"
    );
    assert_eq!(
        (
            CATEGORY_OPAQUE_KEY_TRANSFORM,
            CATEGORY_INVALID_NESTING,
            CATEGORY_VALUE_PARSER
        ),
        ("opaque_key_transform", "invalid_nesting", "value_parser"),
        "the category labels are a dashboard contract"
    );
}

/// A missing-values report gets its own category so a dashboard can count
/// it apart from a generic merge failure, and the report's user-derived
/// paths and routes never become event fields.
#[test]
fn missing_required_values_has_a_dedicated_category() {
    let report = MissingRequiredValues::try_new(
        Some(String::from("demo")),
        vec![MissingRequiredValue::new(
            ConfigPath::new(["url"]),
            Vec::new(),
            false,
        )],
    )
    .expect("one entry forms a non-empty report");
    let error = OrthoError::MissingRequiredValues(Box::new(report));
    assert_eq!(
        error_category(&error),
        CATEGORY_MISSING_REQUIRED_VALUES,
        "a missing-values report must not count as a merge failure"
    );
    assert_eq!(
        CATEGORY_MISSING_REQUIRED_VALUES, "missing_required_values",
        "the category label is a dashboard contract"
    );
}
/// Both profile-metadata failures are profile errors, not merge failures:
/// a dashboard counting profile misconfiguration must see them together.
#[test]
fn profile_metadata_errors_have_the_profile_category() {
    let duplicate = OrthoError::DuplicateProfileRedaction {
        command_path: String::from("tool login"),
        field_name: String::from("token"),
    };
    let unsupported = OrthoError::ProfileMetadataOnUnsupported {
        kind: "redaction records",
    };
    let categories = (error_category(&duplicate), error_category(&unsupported));
    assert_eq!(
        categories,
        (CATEGORY_PROFILE, CATEGORY_PROFILE),
        "both profile-metadata errors must count as profile failures"
    );
    assert_eq!(
        CATEGORY_PROFILE, "profile",
        "the profile category label is a dashboard contract"
    );
}
