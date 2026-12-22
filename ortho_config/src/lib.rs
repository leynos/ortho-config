#![cfg_attr(docsrs, feature(doc_cfg))]

//! Core crate for the `OrthoConfig` configuration framework.
//!
//! Defines the [`OrthoConfig`] trait, error types and sanitization helpers used
//! to layer configuration from the CLI, files and environment. The derive macro
//! lives in the companion `ortho_config_macros` crate.

#[cfg(all(feature = "yaml", not(feature = "serde_json")))]
compile_error!("The `serde_json` feature must be enabled when `yaml` support is active.");

pub use ortho_config_macros::{
    OrthoConfig, OrthoConfigSubcommandDocs, RequiredConfigSchema, SelectedSubcommandMerge,
};

/// Re-export used by derive-generated code (`ortho_config::figment::...`).
///
/// This keeps downstream `#[derive(OrthoConfig)]` users from needing a direct
/// `figment` dependency unless their own source imports `figment` APIs.
pub use figment;
#[cfg(feature = "json5")]
#[cfg_attr(docsrs, doc(cfg(feature = "json5")))]
pub use figment_json5;
#[cfg(feature = "json5")]
#[cfg_attr(docsrs, doc(cfg(feature = "json5")))]
pub use json5;
#[cfg(feature = "serde_json")]
pub use serde_json;
#[cfg(feature = "yaml")]
#[cfg_attr(docsrs, doc(cfg(feature = "yaml")))]
pub use serde_saphyr;
#[cfg(feature = "toml")]
#[cfg_attr(docsrs, doc(cfg(feature = "toml")))]
pub use toml;
/// Re-export used by derive-generated environment-key normalization via
/// `ortho_config::uncased::Uncased`.
pub use uncased;
#[cfg(any(unix, target_os = "redox"))]
#[cfg_attr(docsrs, doc(cfg(any(unix, target_os = "redox"))))]
/// Re-export for XDG discovery helpers used by Unix-like and Redox targets.
///
/// Consumers can use `ortho_config::xdg` directly instead of adding a separate
/// `xdg` dependency when interacting with XDG paths.
pub use xdg;

pub mod agent_context;
pub mod cargo;
mod csv_env;
#[cfg(feature = "serde_json")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde_json")))]
pub mod declarative;
pub mod discovery;
pub mod docs;
mod env_source;
mod error;
pub mod file;
pub mod localizer;
mod merge;
mod merge_telemetry;
mod post_merge;
pub mod profile;
// The schema model and collector are expressed over `serde_json::Value`, which
// is the projection every loader already merges through, so the module has no
// meaning when that optional dependency is absent.
#[cfg(feature = "serde_json")]
mod required_values;
mod result_ext;
pub mod subcommand;
#[cfg(feature = "serde_json")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde_json")))]
pub use crate::subcommand::SubcmdConfigMerge;
#[cfg(feature = "serde_json")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde_json")))]
pub use agent_context::json::{serialize_agent_context, serialize_agent_context_pretty};
pub use agent_context::{
    AGENT_CONTEXT_KIND_SUFFIX, AccessibilityPolicy, AgentCommand, AgentContext, AgentExample,
    AgentInput, AgentPolicy, AsyncSubmission, AsyncSubmissionMode, ClosedStdinPolicy,
    DeliveryRoute, InheritancePolicy, InteractionMode, MutationEffect,
    ORTHO_AGENT_CONTEXT_SCHEMA_VERSION, PaginationContract, PlainPolicy, PolicyMode,
    ProfileFieldRedaction, ProfileSelectionContract, ProfilesDeclaration, RenderWidth,
    RendererContract, RendererField, RendererFieldLocalization, RendererRecord, SkillCommandRef,
    SkillManifest, StreamContent, SupportDeclaration, TogglePolicy, TtyPolicy, agent_context_kind,
};
pub use docs::{
    CliMetadata, ConfigDiscoveryMeta, ConfigFormat, DefaultValue, Deprecation, DocMetadata,
    EnvMetadata, Example, FieldMetadata, FileMetadata, HeadingIds, Link, Note,
    ORTHO_DOCS_IR_VERSION, OrthoConfigDocs, OrthoConfigSubcommandDocs, PathPattern, PrecedenceMeta,
    ProfileFieldExposure, SectionsMetadata, SourceKind, ValueType, WindowsMetadata,
};
#[cfg(feature = "serde_json")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde_json")))]
pub use result_ext::OrthoJsonMergeExt;
pub use result_ext::{IntoFigmentError, OrthoMergeExt, OrthoResultExt, ResultIntoFigment};
#[cfg(feature = "serde_json")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde_json")))]
pub use subcommand::{
    LoadGlobalsAndSelectedSubcommandError, SelectedSubcommandMerge, SelectedSubcommandMergeError,
    SelectedSubcommandSources, load_globals_and_merge_selected_subcommand,
    load_globals_and_merge_selected_subcommand_with_sources,
};
#[cfg(feature = "serde_json")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde_json")))]
pub use subcommand::{
    SubcommandCliMatches, SubcommandFileContext, load_and_merge_subcommand,
    load_and_merge_subcommand_for, load_and_merge_subcommand_for_with_matches,
    load_and_merge_subcommand_for_with_matches_with_sources,
    load_and_merge_subcommand_for_with_matches_with_sources_at,
    load_and_merge_subcommand_for_with_sources, load_and_merge_subcommand_for_with_sources_at,
    load_and_merge_subcommand_with_matches, load_and_merge_subcommand_with_matches_with_sources,
    load_and_merge_subcommand_with_matches_with_sources_at, load_and_merge_subcommand_with_sources,
    load_and_merge_subcommand_with_sources_at,
};

/// Normalize a prefix by trimming trailing underscores and converting
/// to lowercase ASCII.
///
/// # Examples
///
/// ```rust
/// use ortho_config::normalize_prefix;
///
/// assert_eq!(normalize_prefix("FOO__"), "foo");
/// assert_eq!(normalize_prefix("foo"), "foo");
/// assert_eq!(normalize_prefix("Another_App_"), "another_app");
/// assert_eq!(normalize_prefix("___"), "");
/// assert_eq!(normalize_prefix("FÖÖ_"), "fÖÖ"); // ASCII-only lowercasing; non-ASCII remains unchanged
/// ```
#[must_use]
pub fn normalize_prefix(prefix: &str) -> String {
    prefix.trim_end_matches('_').to_ascii_lowercase()
}

pub use csv_env::CsvEnv;
#[cfg(feature = "serde_json")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde_json")))]
pub use declarative::{DeclarativeMerge, MergeComposer, MergeLayer, MergeProvenance};
pub use discovery::{
    AutomaticMode, ConfigDiscovery, ConfigDiscoveryBuilder, ConfigFilePolicy, ConfigPathSelector,
    DiscoveryLayersOutcome, DiscoveryLoadOutcome, DiscoveryScope, ExplicitMode, FileLayerOutcome,
    LayerDiscoveryOutcome, ResolvedSelection,
};
pub use env_source::{
    EnvSource, MapEnv, ProcessEnv, ScanEnvSource, SharedEnvSource, SharedScanEnvSource,
    process_env_source, process_scan_env_source,
};
pub use error::{
    ConfigPath, MissingRequiredValue, MissingRequiredValues, OrthoError, SupplyRoute,
    is_display_request,
};
pub use file::{FileLayerChain, MAX_EXTENDS_DEPTH, load_config_file, load_config_file_as_chain};
pub use localizer::{
    ArgLocalizationIds, CLAP_ERROR_IDS, ClapErrorTranslation, ConfigLocaleResolver,
    EnvLocaleResolver, FixedLocaleResolver, FluentBundleSource, FluentLocalizer,
    FluentLocalizerBuilder, FluentLocalizerError, FluentValue, FormattingIssue,
    FormattingIssueReporter, LocaleResolver, LocalizationArgs, LocalizeCmd, LocalizedParse,
    Localizer, NoOpLocalizer, OrthoConfigLocalization, WithBase, clap_error_formatter,
    localize_clap_error, localize_clap_error_with_command, message_id_for, parse_localized_command,
};
/// Re-export sanitization helpers used to strip `None` fields and produce a
/// Figment provider.
///
/// # Examples
///
/// ```rust,no_run
/// use ortho_config::{sanitize_value, sanitized_provider, OrthoResult};
/// #[derive(serde::Serialize)]
/// struct CLI { flag: Option<()> }
///
/// # fn main() -> OrthoResult<()> {
/// let cli = CLI { flag: None };
/// let provider = sanitized_provider(&cli)?; // ready to merge over defaults
/// let _json = sanitize_value(&cli)?;        // raw serialized value with `None`s removed
/// # let _ = provider;
/// # Ok(())
/// # }
/// ```
#[cfg(feature = "serde_json")]
pub use merge::{CliValueExtractor, sanitize_value, sanitized_provider, value_without_nones};
pub use ortho_l10n::{LanguageIdentifier, langid};
pub use post_merge::{PostMergeContext, PostMergeHook};
pub use profile::{ProfileLoadOutcome, ProfileName, ProfileSource, SelectedProfile};
#[cfg(feature = "serde_json")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde_json")))]
pub use required_values::{
    Activation, CliFlagHint, RequiredConfigSchema, RequiredSchemaError, RequiredSchemaStack,
    RouteHints, SchemaChildren, SchemaField, ensure_no_missing_required_values,
    program_label_from_args,
};
use std::sync::Arc;

#[doc(hidden)]
pub mod __private {
    //! Runtime hooks emitted by derive-generated source-aware loading methods.
    //!
    //! This boundary keeps macro expansion independent of `tracing` while
    //! ensuring it can record only the merge layer's bounded telemetry fields.

    /// Record the start of a derived configuration load using injected sources.
    pub fn source_aware_derived_load_started() {
        crate::merge_telemetry::source_aware_derived_load_started();
    }

    /// Record a derived injected-load result using its bounded error category.
    pub fn source_aware_derived_load_finished<T>(result: &crate::OrthoResult<T>) {
        crate::merge_telemetry::source_aware_derived_load_finished(result);
    }

    /// Record the start of a profile-aware derived load.
    pub fn profile_load_started() {
        crate::merge_telemetry::profile_load_started();
    }

    /// Record a profile-aware derived-load result using its bounded category.
    pub fn profile_load_finished<T>(result: &crate::OrthoResult<T>) {
        crate::merge_telemetry::profile_load_finished(result);
    }

    /// Record the start of an injected profile-aware derived load.
    pub fn profile_load_injected_started() {
        crate::merge_telemetry::profile_load_injected_started();
    }

    /// Record an injected profile-aware result using its bounded category.
    pub fn profile_load_injected_finished<T>(result: &crate::OrthoResult<T>) {
        crate::merge_telemetry::profile_load_injected_finished(result);
    }
}

/// Trait implemented for structs that represent application configuration.
pub trait OrthoConfig: Sized + serde::de::DeserializeOwned {
    /// Run an opted-in subcommand hook after successful typed extraction.
    ///
    /// Manual implementations and derives without the attribute skip context
    /// construction. For example, an ordinary parser needs no provenance scan.
    ///
    /// # Errors
    ///
    /// Propagates the configured hook's validation error.
    #[doc(hidden)]
    fn __ortho_config_subcommand_hook(
        &mut self,
        _context: impl FnOnce() -> PostMergeContext,
    ) -> OrthoResult<()> {
        Ok(())
    }

    /// Loads configuration from command-line arguments, environment variables
    /// and configuration files using the standard precedence rules.
    ///
    /// Command-line arguments have the highest precedence, followed by
    /// environment variables and finally configuration files. Default values
    /// specified via `#[ortho_config(default = ...)]` sit at the lowest
    /// precedence level.
    ///
    /// ```rust,no_run
    /// use ortho_config::{OrthoConfig, OrthoResult};
    /// use serde::Deserialize;
    ///
    /// #[derive(Deserialize, OrthoConfig)]
    /// struct AppConfig {
    ///     port: u16,
    /// }
    ///
    /// # fn main() -> OrthoResult<()> {
    /// let _cfg = AppConfig::load()?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an [`crate::OrthoError`] if parsing command-line arguments, reading
    /// files or deserializing configuration fails.
    fn load() -> OrthoResult<Self> {
        Self::load_from_iter(std::env::args_os())
    }

    /// Loads configuration from the provided iterator of command-line
    /// arguments.
    ///
    /// # Errors
    ///
    /// Returns an [`crate::OrthoError`] if parsing command-line arguments, reading
    /// files or deserializing configuration fails.
    fn load_from_iter<I, T>(iter: I) -> OrthoResult<Self>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone;

    /// Loads configuration using injected discovery and merge environment
    /// sources.
    ///
    /// The discovery source resolves named configuration-path and platform
    /// directory variables. The merge source enumerates the application
    /// variables that form the environment layer. A single [`MapEnv`] can back
    /// both: coerce separate `Arc` clones to [`SharedEnvSource`] and
    /// [`SharedScanEnvSource`].
    ///
    /// Manual implementations retain process-backed behaviour unless they
    /// override this method. Derived implementations use both sources for the
    /// complete configuration resolution.
    ///
    /// # Errors
    ///
    /// Returns an [`crate::OrthoError`] if parsing command-line arguments,
    /// reading files, or deserializing configuration fails.
    fn load_from_iter_with_sources<I, T>(
        iter: I,
        discovery: SharedEnvSource,
        merge: SharedScanEnvSource,
    ) -> OrthoResult<Self>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        let _ = (discovery, merge);
        Self::load_from_iter(iter)
    }

    /// Loads configuration from one injected environment backing both the
    /// discovery and merge layers.
    ///
    /// This is the common test shape: a single [`MapEnv`] carries the
    /// variables, the configuration-path selector, and the working directory
    /// ([`MapEnv::with_current_dir`]), so nothing reads the process. It is a
    /// thin wrapper over [`Self::load_from_iter_with_sources`] and shares its
    /// contract for manual implementations.
    ///
    /// ```rust
    /// use ortho_config::{MapEnv, OrthoConfig, OrthoResult};
    /// use serde::Deserialize;
    /// use std::sync::Arc;
    ///
    /// #[derive(Deserialize, OrthoConfig)]
    /// #[ortho_config(prefix = "APP_")]
    /// struct AppConfig {
    ///     port: u16,
    /// }
    ///
    /// # fn main() -> OrthoResult<()> {
    /// // Pinning the directory keeps the load off the process's own; an
    /// // unpinned map still reports the process working directory.
    /// let env = Arc::new(
    ///     MapEnv::new()
    ///         .with_current_dir("/nonexistent/app-project")
    ///         .with_var("APP_PORT", "8080"),
    /// );
    /// let cfg = AppConfig::load_from_iter_with_env(["app"], env)?;
    /// assert_eq!(cfg.port, 8080);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an [`crate::OrthoError`] if parsing command-line arguments,
    /// reading files, or deserializing configuration fails.
    fn load_from_iter_with_env<I, T, E>(iter: I, env: Arc<E>) -> OrthoResult<Self>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
        E: EnvSource + ScanEnvSource + 'static,
    {
        Self::load_from_iter_with_sources(iter, env.clone(), env)
    }

    /// Prefix used for environment variables and subcommand configuration.
    #[must_use]
    // Intentionally non-const so implementations can read runtime information.
    fn prefix() -> &'static str {
        ""
    }
}

/// Canonical result type for public APIs in this crate.
///
/// Errors are wrapped in an `Arc` to reduce the size of `Result` and avoid
/// `clippy::result_large_err` on public signatures while keeping rich error
/// variants internally. This keeps call-sites lightweight and encourages cheap
/// cloning while propagating errors.
pub type OrthoResult<T> = std::result::Result<T, Arc<OrthoError>>;
