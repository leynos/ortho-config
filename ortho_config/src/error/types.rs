//! Primary error enum for configuration loading flows.

use figment::Error as FigmentError;
use thiserror::Error;

use crate::profile::{AvailableProfileNames, ProfileSource};

use super::aggregate::AggregatedErrors;
use super::missing::MissingRequiredValues;

/// Errors that can occur while loading configuration.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum OrthoError {
    /// Error parsing command-line arguments.
    #[error("Failed to parse command-line arguments: {0}")]
    CliParsing(#[from] Box<clap::Error>),

    /// Error originating from a configuration file.
    #[error("Configuration file error in '{path}': {source}")]
    File {
        /// Path that triggered the configuration failure.
        path: std::path::PathBuf,
        /// Underlying error reported by the file loader.
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },

    /// Error converting an inferred clap string default for a field.
    #[error("Failed to convert inferred clap default for '{key}'")]
    DefaultValueConversion {
        /// Configuration key whose inferred default could not be converted.
        key: String,
    },

    /// Cycle detected while resolving `extends`.
    #[error("cyclic extends detected: {cycle}")]
    CyclicExtends {
        /// Chain of configuration files participating in the cycle.
        cycle: String,
    },

    /// An `extends` chain names more files than the loader accepts.
    ///
    /// The traversal stops before reading the file that would exceed the
    /// limit, so the error names the chain resolved so far plus the file that
    /// could not be admitted.
    #[error("extends chain exceeds the maximum depth of {limit} files: {chain}")]
    ExtendsDepthExceeded {
        /// Maximum number of files permitted in one `extends` chain.
        limit: usize,
        /// Chain of configuration files in resolution order, ending with the
        /// file that exceeded the limit.
        chain: String,
    },

    /// Error while gathering configuration from providers.
    #[error("Failed to gather configuration: {0}")]
    Gathering(#[from] Box<FigmentError>),

    /// Failure merging CLI values over configuration sources.
    #[error("Failed to merge CLI with configuration: {source}")]
    Merge {
        /// Underlying error describing the merge failure.
        #[source]
        source: Box<FigmentError>,
    },

    /// Validation failures when building configuration.
    #[error("Validation failed for '{key}': {message}")]
    Validation {
        /// Configuration key that failed validation.
        key: String,
        /// Human-readable explanation of the validation failure.
        message: String,
    },

    /// A selected profile does not exist in the file chain.
    #[error("unknown profile '{selected}' selected via {selection_source}: {available}")]
    UnknownProfile {
        /// The selected profile name that could not be found.
        selected: String,
        /// How the selection was supplied.
        ///
        /// Named `selection_source` because thiserror reserves the field name
        /// `source` for the error source chain, and this field holds
        /// selection metadata rather than an error.
        selection_source: ProfileSource,
        /// Sorted profile names the file chain defines, rendered capped.
        available: AvailableProfileNames,
    },

    /// A profile name violates the `[A-Za-z0-9_-]+` grammar.
    #[error("invalid profile name '{name}': names must match [A-Za-z0-9_-]+")]
    InvalidProfileName {
        /// The offending name.
        name: String,
    },

    /// A profile name is reserved.
    #[error("profile name '{name}' is reserved")]
    ReservedProfileName {
        /// The reserved name.
        name: String,
    },

    /// A profile table defines a key `OrthoConfig` reserves.
    #[error("profile '{profile}' must not define the forbidden key '{key}'")]
    ProfileForbiddenKey {
        /// The profile name.
        profile: String,
        /// The forbidden key.
        key: String,
    },

    /// A redaction record repeats an identity already present in the list.
    #[error("duplicate profile redaction for field '{field_name}' at command [{command_path}]")]
    DuplicateProfileRedaction {
        /// Space-joined command path; a public identity, never field content.
        command_path: String,
        /// The emitted metadata field name.
        field_name: String,
    },

    /// Profile-only metadata was attached to an unsupported declaration.
    #[error("cannot declare profile {kind} on an unsupported profiles declaration")]
    ProfileMetadataOnUnsupported {
        /// The metadata kind, such as `redaction records`.
        kind: &'static str,
    },

    /// Multiple errors occurred while loading configuration.
    #[error("multiple configuration errors:\n{0}")]
    Aggregate(Box<AggregatedErrors>),

    /// One or more required configuration values are absent after every layer
    /// has been merged.
    ///
    /// The payload is boxed because it carries an ordered list of paths and
    /// routes, and an `OrthoError` is expected to stay small on the error path.
    #[error("{0}")]
    MissingRequiredValues(Box<MissingRequiredValues>),
}
