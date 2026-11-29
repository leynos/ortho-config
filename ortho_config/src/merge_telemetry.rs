//! Bounded structured telemetry for environment-layer merging.
//!
//! Merge operations handle environment keys and values, file-derived layers,
//! and deserialisation errors. None of those data are safe event fields. This
//! module therefore accepts no caller-controlled text: every emitted field is
//! selected from one of the closed vocabularies below.
//!
//! When the optional `metrics` feature is enabled, the same closed vocabulary
//! labels merge attempt and terminal-outcome counters. The library installs no
//! recorder, so embedding applications retain ownership of metric export.

use crate::{OrthoError, OrthoResult};

/// The merge provider delegates enumeration to the live process.
const SOURCE_PROCESS: &str = "process";

/// The merge provider scans a caller-supplied source.
const SOURCE_INJECTED: &str = "injected";

/// A direct `CsvEnv` provider operation.
const OPERATION_CSV_ENV: &str = "csv_env";

/// A derive-generated complete configuration load.
const OPERATION_DERIVED_LOAD: &str = "derived_load";

/// A derive-generated load that also resolves a profile selection.
const OPERATION_PROFILE_LOAD: &str = "profile_load";

/// A source-aware subcommand defaults-and-CLI load.
const OPERATION_SUBCOMMAND_LOAD: &str = "subcommand_load";

/// The operation has selected its environment source and begun work.
const OUTCOME_ATTEMPT: &str = "attempt";

/// The operation produced a configuration layer or configuration value.
const OUTCOME_SUCCESS: &str = "success";

/// The operation returned an error after selecting its environment source.
const OUTCOME_FAILURE: &str = "failure";

/// No error applies to an attempt or successful operation.
const CATEGORY_NONE: &str = "none";

/// A `map` or `filter_map` closure could not be replayed under injection.
const CATEGORY_OPAQUE_KEY_TRANSFORM: &str = "opaque_key_transform";

/// A registered per-path parser rejected its field's raw environment value.
const CATEGORY_VALUE_PARSER: &str = "value_parser";

/// A transformed environment key could not form an object layer.
const CATEGORY_INVALID_NESTING: &str = "invalid_nesting";

/// Command-line parsing prevented a complete source-aware load.
const CATEGORY_CLI: &str = "cli";

/// An inferred clap string default could not be parsed by its value parser.
const CATEGORY_DEFAULT_VALUE_CONVERSION: &str = "default_value_conversion";

/// Configuration-file gathering prevented a complete source-aware load.
const CATEGORY_FILE: &str = "file";

/// A configuration `extends` cycle prevented loading.
const CATEGORY_CYCLIC_EXTENDS: &str = "cyclic_extends";

/// A configuration `extends` chain was deeper than the loader permits.
const CATEGORY_EXTENDS_DEPTH: &str = "extends_depth";

/// A Figment provider could not gather a configuration layer.
const CATEGORY_GATHERING: &str = "gathering";

/// Layer extraction or CLI merging failed.
const CATEGORY_MERGE: &str = "merge";

/// A loaded value did not meet the configuration's validation rules.
const CATEGORY_VALIDATION: &str = "validation";

/// Profile selection or profile-table validation prevented loading.
const CATEGORY_PROFILE: &str = "profile";

/// Several loading errors were retained for reporting together.
const CATEGORY_AGGREGATE: &str = "aggregate";

/// Required configuration values were still absent after every layer merged.
///
/// The report's paths and routes are user-derived data, so they never become
/// event fields; only this fixed category is emitted.
const CATEGORY_MISSING_REQUIRED_VALUES: &str = "missing_required_values";

/// Record the decision to gather an environment layer from the live process.
pub(super) fn csv_env_process_started() {
    attempt(OPERATION_CSV_ENV, SOURCE_PROCESS);
}

/// Record the decision to gather an environment layer from an injected source.
pub(super) fn csv_env_injected_started() {
    attempt(OPERATION_CSV_ENV, SOURCE_INJECTED);
}

/// Record a successful process-backed CSV environment merge.
pub(super) fn csv_env_process_succeeded() {
    success(OPERATION_CSV_ENV, SOURCE_PROCESS);
}

/// Record a successful injected CSV environment merge.
pub(super) fn csv_env_injected_succeeded() {
    success(OPERATION_CSV_ENV, SOURCE_INJECTED);
}

/// Why a direct `CsvEnv` collection failed, in merge telemetry's vocabulary.
///
/// The variants are the complete set of collection failures, so a caller
/// cannot invent an unbounded category label.
#[derive(Clone, Copy, Debug)]
pub(super) enum CsvEnvFailure {
    /// A `map` or `filter_map` closure could not be replayed under injection.
    OpaqueKeyTransform,
    /// A transformed environment key could not form an object layer.
    InvalidNesting,
    /// A registered per-path parser rejected its field's raw value.
    ValueParser,
}

impl CsvEnvFailure {
    /// Reduce the failure to its stable category label.
    const fn category(self) -> &'static str {
        match self {
            Self::OpaqueKeyTransform => CATEGORY_OPAQUE_KEY_TRANSFORM,
            Self::InvalidNesting => CATEGORY_INVALID_NESTING,
            Self::ValueParser => CATEGORY_VALUE_PARSER,
        }
    }
}

/// Record a CSV environment merge failure without exposing provider data.
pub(super) fn csv_env_failed(is_injected: bool, reason: CsvEnvFailure) {
    let source = if is_injected {
        SOURCE_INJECTED
    } else {
        SOURCE_PROCESS
    };
    failure(OPERATION_CSV_ENV, source, reason.category());
}

/// Record the start of a generated load that has both injected sources.
pub(crate) fn source_aware_derived_load_started() {
    attempt(OPERATION_DERIVED_LOAD, SOURCE_INJECTED);
}

/// Record the terminal outcome of a generated load without serialising errors.
pub(crate) fn source_aware_derived_load_finished<T>(result: &OrthoResult<T>) {
    result_outcome(OPERATION_DERIVED_LOAD, SOURCE_INJECTED, result);
}

/// Record the start of a profile-aware generated load.
///
/// The process-backed profile entry points take no injected source: they read
/// the selector and the environment layer from the live process, so this
/// boundary is labelled [`SOURCE_PROCESS`] rather than [`SOURCE_INJECTED`].
/// Their injected counterparts are labelled by
/// [`profile_load_injected_started`] and [`profile_load_injected_finished`].
pub(crate) fn profile_load_started() {
    attempt(OPERATION_PROFILE_LOAD, SOURCE_PROCESS);
}

/// Record the terminal outcome of a profile-aware generated load.
pub(crate) fn profile_load_finished<T>(result: &OrthoResult<T>) {
    result_outcome(OPERATION_PROFILE_LOAD, SOURCE_PROCESS, result);
}

/// Record the start of a profile-aware generated load from injected sources.
pub(crate) fn profile_load_injected_started() {
    attempt(OPERATION_PROFILE_LOAD, SOURCE_INJECTED);
}

/// Record the terminal outcome of an injected profile-aware generated load.
pub(crate) fn profile_load_injected_finished<T>(result: &OrthoResult<T>) {
    result_outcome(OPERATION_PROFILE_LOAD, SOURCE_INJECTED, result);
}

/// Record the start of a source-aware subcommand load.
pub(super) fn source_aware_subcommand_load_started() {
    attempt(OPERATION_SUBCOMMAND_LOAD, SOURCE_INJECTED);
}

/// Record the terminal outcome of a source-aware subcommand load.
pub(super) fn source_aware_subcommand_load_finished<T>(result: &OrthoResult<T>) {
    result_outcome(OPERATION_SUBCOMMAND_LOAD, SOURCE_INJECTED, result);
}

/// Emit a decision event using only closed operation, source, and outcome sets.
fn attempt(operation: &'static str, source: &'static str) {
    tracing::debug!(
        event = "merge.layer",
        operation,
        source,
        outcome = OUTCOME_ATTEMPT,
        category = CATEGORY_NONE,
        "environment merge started"
    );
    count_attempt(operation, source);
}

/// Emit a successful terminal event using the fixed no-error category.
fn success(operation: &'static str, source: &'static str) {
    tracing::debug!(
        event = "merge.layer",
        operation,
        source,
        outcome = OUTCOME_SUCCESS,
        category = CATEGORY_NONE,
        "environment merge finished"
    );
    count_outcome(operation, source, OUTCOME_SUCCESS, CATEGORY_NONE);
}

/// Emit a failed terminal event after reducing an error to a closed category.
fn failure(operation: &'static str, source: &'static str, category: &'static str) {
    tracing::debug!(
        event = "merge.layer",
        operation,
        source,
        outcome = OUTCOME_FAILURE,
        category,
        "environment merge failed"
    );
    count_outcome(operation, source, OUTCOME_FAILURE, category);
}

/// Record a result while ensuring error contents never become event fields.
fn result_outcome<T>(operation: &'static str, source: &'static str, result: &OrthoResult<T>) {
    match result {
        Ok(_) => success(operation, source),
        Err(error) => failure(operation, source, error_category(error)),
    }
}

/// Reduce a configuration error to the merge telemetry's closed vocabulary.
const fn error_category(error: &OrthoError) -> &'static str {
    match error {
        OrthoError::CliParsing(_) => CATEGORY_CLI,
        OrthoError::DefaultValueConversion { .. } => CATEGORY_DEFAULT_VALUE_CONVERSION,
        OrthoError::File { .. } => CATEGORY_FILE,
        OrthoError::CyclicExtends { .. } => CATEGORY_CYCLIC_EXTENDS,
        OrthoError::ExtendsDepthExceeded { .. } => CATEGORY_EXTENDS_DEPTH,
        OrthoError::Gathering(_) => CATEGORY_GATHERING,
        OrthoError::Merge { .. } => CATEGORY_MERGE,
        OrthoError::Validation { .. } => CATEGORY_VALIDATION,
        OrthoError::UnknownProfile { .. }
        | OrthoError::InvalidProfileName { .. }
        | OrthoError::ReservedProfileName { .. }
        | OrthoError::ProfileForbiddenKey { .. }
        | OrthoError::DuplicateProfileRedaction { .. }
        | OrthoError::ProfileMetadataOnUnsupported { .. } => CATEGORY_PROFILE,
        OrthoError::Aggregate(_) => CATEGORY_AGGREGATE,
        OrthoError::MissingRequiredValues(_) => CATEGORY_MISSING_REQUIRED_VALUES,
    }
}


/// Increment the optional counter for a merge operation entering its boundary.
#[cfg(feature = "metrics")]
fn count_attempt(operation: &'static str, source: &'static str) {
    metrics::counter!(
        "ortho_config.merge.attempts",
        "operation" => operation,
        "source" => source,
        "outcome" => OUTCOME_ATTEMPT,
        "category" => CATEGORY_NONE,
    )
    .increment(1);
}


/// Keeps attempt emission feature-independent when metric support is disabled.
///
/// The parameters are intentionally unused: without `metrics`, this library
/// emits no counter and does not require an application to install a recorder.
#[cfg(not(feature = "metrics"))]
const fn count_attempt(_operation: &'static str, _source: &'static str) {}


/// Increment the optional counter for a completed merge operation.
#[cfg(feature = "metrics")]
fn count_outcome(
    operation: &'static str,
    source: &'static str,
    outcome: &'static str,
    category: &'static str,
) {
    metrics::counter!(
        "ortho_config.merge.outcomes",
        "operation" => operation,
        "source" => source,
        "outcome" => outcome,
        "category" => category,
    )
    .increment(1);
}


/// Keeps outcome emission feature-independent when metric support is disabled.
///
/// No counter is emitted and the application remains free to choose whether it
/// installs a metrics recorder.
#[cfg(not(feature = "metrics"))]
const fn count_outcome(
    _operation: &'static str,
    _source: &'static str,
    _outcome: &'static str,
    _category: &'static str,
) {
}


#[cfg(test)]
mod tests {
    //! Telemetry vocabulary checks for terminal loading decisions.
    use super::{CATEGORY_MISSING_REQUIRED_VALUES, CATEGORY_PROFILE, error_category};
    use crate::{ConfigPath, MissingRequiredValue, MissingRequiredValues, OrthoError};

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
}
