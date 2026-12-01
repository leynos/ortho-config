//! Environment provider that parses comma-separated lists.
//!
//! Wraps `figment::providers::Env` and converts values containing commas
//! into arrays unless they look like structured data (starting with `[` or
//! `{` or a quote). This allows environment variables such as
//! `DDLINT_RULES=A,B,C` to be deserialized as `Vec<String>`. Values with
//! embedded commas must be wrapped in quotes or brackets to avoid being split.

use figment::providers::Env;
use figment::{
    Profile, Provider,
    error::Error,
    util::nest,
    value::{Dict, Map, Value},
};
use std::ops::Deref;
use uncased::{Uncased, UncasedStr};

mod injected;

mod merge;

mod options;

mod parse;

mod value_parser;
use crate::merge_telemetry::{self, CsvEnvFailure};
use merge::merge_dicts;
use options::{Csv, KeyMapping, KeyTransform, Lowercase, Options, Uppercase};
use parse::{CollectError, ConfigKey, RawValue};

/// Environment provider with CSV list support.
///
/// Wraps the standard [`Env`] provider to interpret comma-separated
/// values as arrays, whilst leaving JSON strings untouched.
#[derive(Clone)]
pub struct CsvEnv {
    /// Inner environment provider that performs the actual variable access.
    inner: Env,
    /// Replayable key transforms and the optional injected source used by
    /// `data()`.
    options: Options,
}

impl CsvEnv {
    /// Create an unprefixed provider.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use ortho_config::CsvEnv;
    /// let env = CsvEnv::raw();
    /// let _ = env;
    /// ```
    #[must_use]
    pub fn raw() -> Self {
        Self::new(Env::raw(), None)
    }

    /// Create a provider using `prefix`.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use ortho_config::CsvEnv;
    /// let env = CsvEnv::prefixed("APP_");
    /// let _ = env;
    /// ```
    #[must_use]
    pub fn prefixed(prefix: &str) -> Self {
        Self::new(Env::prefixed(prefix), Some(prefix.into()))
    }

    /// Split keys at `pattern`.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use ortho_config::CsvEnv;
    /// let env = CsvEnv::raw().split("__");
    /// let _ = env;
    /// ```
    #[must_use]
    pub fn split(mut self, pattern: &str) -> Self {
        self.inner = self.inner.split(pattern);
        self.options
            .mappings
            .push(KeyMapping::Split(pattern.into()));
        self.options.lowercase = Lowercase::Enabled;
        self
    }

    /// Map keys using `mapper`.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use ortho_config::CsvEnv;
    /// use uncased::Uncased;
    /// let env = CsvEnv::raw().map(|k| Uncased::from(format!("APP_{k}")));
    /// let _ = env;
    /// ```
    #[must_use]
    pub fn map<F>(mut self, mapper: F) -> Self
    where
        F: Fn(&UncasedStr) -> Uncased<'_> + Clone + 'static,
    {
        self.inner = self.inner.map(mapper);
        self.options.key_transform = KeyTransform::Opaque;
        self
    }

    /// Filter and map keys using `f`.
    ///
    /// # Examples
    ///
    /// ```rust,ignore
    /// use ortho_config::CsvEnv;
    /// use uncased::Uncased;
    /// let env = CsvEnv::raw().filter_map(|k| k.strip_prefix("APP_").map(Uncased::from));
    /// // requires `UncasedStr::strip_prefix`; shown for illustration only
    /// let _ = env;
    /// ```
    #[must_use]
    pub fn filter_map<F>(mut self, f: F) -> Self
    where
        F: Fn(&UncasedStr) -> Option<Uncased<'_>> + Clone + 'static,
    {
        self.inner = self.inner.filter_map(f);
        self.options.key_transform = KeyTransform::Opaque;
        self
    }

    /// Whether to lowercase keys before emitting them.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use ortho_config::CsvEnv;
    /// let env = CsvEnv::raw().lowercase(true);
    /// let _ = env;
    /// ```
    #[must_use]
    pub fn lowercase(mut self, lowercase: bool) -> Self {
        self.inner = self.inner.lowercase(lowercase);
        self.options.lowercase = Lowercase::from_bool(lowercase);
        self
    }

    /// Whether to uppercase keys before splitting and lowercasing them.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use ortho_config::CsvEnv;
    /// let env = CsvEnv::raw().uppercase(true);
    /// let _ = env;
    /// ```
    #[must_use]
    pub fn uppercase(mut self, uppercase: bool) -> Self {
        let uppercase_transform = Uppercase::from_bool(uppercase);
        self.inner = self.inner.map(move |source_key| {
            let key_name = source_key.as_str();
            if uppercase_transform.is_enabled() {
                Uncased::from(key_name.to_ascii_uppercase())
            } else {
                Uncased::from(key_name)
            }
        });
        self.options
            .mappings
            .push(KeyMapping::Uppercase(uppercase_transform));
        self.options.lowercase = Lowercase::Enabled;
        self
    }

    /// Whether comma-containing values should be parsed as CSV lists.
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use ortho_config::CsvEnv;
    /// let env = CsvEnv::raw().csv(false);
    /// let _ = env;
    /// ```
    #[must_use]
    pub const fn csv(mut self, csv: bool) -> Self {
        self.options.csv = Csv::from_bool(csv);
        self
    }

    /// Read variables from `source` instead of the process environment.
    ///
    /// This path replays the provider's declarative key transforms. It rejects
    /// arbitrary [`Self::map`] and [`Self::filter_map`] closures, because their
    /// behaviour cannot be recovered from the wrapped [`Env`].
    ///
    /// # Examples
    ///
    /// ```rust,no_run
    /// use ortho_config::{CsvEnv, MapEnv};
    /// use std::sync::Arc;
    ///
    /// let source = Arc::new(MapEnv::new().with_var("APP_HOST", "localhost"));
    /// let env = CsvEnv::prefixed("APP_").with_source(source);
    /// let _ = env;
    /// ```
    #[must_use]
    pub fn with_source(mut self, source: crate::SharedScanEnvSource) -> Self {
        self.options.source = Some(source);
        self
    }

    /// Delegate process-backed enumeration to Figment without replaying it.
    ///
    /// Retaining this delegation pins the default path to Figment's exact
    /// semantics; only injected sources use the declarative replay below.
    fn iter(&self) -> impl Iterator<Item = (Uncased<'static>, String)> + '_ {
        self.inner.iter()
    }

    /// Pair an existing Figment provider with replayable transform options.
    ///
    /// Providers converted through [`From<Env>`] cannot expose their transform
    /// history, so that conversion marks the key transform opaque separately.
    fn new(inner: Env, prefix: Option<String>) -> Self {
        Self {
            inner,
            options: Options::new(prefix),
        }
    }

    /// Nest one parsed value under its dotted key.
    ///
    /// Every key that reaches this helper has already been filtered to a
    /// non-empty, fully populated path, so a non-object result is a defensive
    /// failure rather than an expected input shape. Keeping it separate gives
    /// that branch a direct test seam without exposing it publicly.
    fn nest_entry(key: &Uncased<'_>, value: Value) -> Result<Dict, CollectError> {
        nest(key.as_str(), value).into_dict().ok_or_else(|| {
            CollectError::from_message(format!(
                "environment key `{key}` produced a non-object value"
            ))
        })
    }

    /// Build the provider data after the caller has recorded its source choice.
    ///
    /// Keeping collection separate from telemetry guarantees exactly one
    /// terminal event for either source path, including early provider errors.
    /// Each failure carries the [`CsvEnvFailure`] cause that produced it, so
    /// the terminal event never has to inspect provider state.
    fn collect_data(&self) -> Result<Map<Profile, Dict>, CollectError> {
        let mut dict = Dict::new();
        let injected_entries = self
            .options
            .source
            .is_some()
            .then(|| self.injected_entries())
            .transpose()
            .map_err(|error| CollectError::new(CsvEnvFailure::OpaqueKeyTransform, *error))?;
        let entries = injected_entries.unwrap_or_else(|| self.iter().collect());
        for (k, v) in entries {
            let value = self.parse_entry_value(ConfigKey::new(k.as_str()), RawValue::new(&v))?;
            dict = merge_dicts(dict, Self::nest_entry(&k, value)?)
                .map_err(|error| CollectError::new(CsvEnvFailure::InvalidNesting, *error))?;
        }
        Ok(self.inner.profile.collect(dict))
    }
}

impl Provider for CsvEnv {
    /// Preserve Figment's metadata for diagnostics and provider composition.
    fn metadata(&self) -> figment::Metadata {
        self.inner.metadata()
    }

    /// Preserve the inner provider's profile when collecting replayed entries.
    fn profile(&self) -> Option<Profile> {
        Some(self.inner.profile.clone())
    }

    /// Collect process-backed or injected entries and emit bounded telemetry.
    ///
    /// Each normal return emits exactly one `merge.layer` attempt event and
    /// exactly one terminal event. `source` reports where the layer was read:
    /// `injected` when [`CsvEnv::with_source`] supplied a scanning source, and
    /// `process` otherwise. A successful collection emits `success` with the
    /// fixed `none` category, including an empty layer; later extraction,
    /// validation, or CLI merging is a different operation and does not
    /// retroactively change this event.
    ///
    /// Failure categories describe the cause carried by the private
    /// collection failure, not the provider's configuration:
    /// `opaque_key_transform` means the injected path could not replay the key
    /// transform, `invalid_nesting` means a key path could not form one
    /// coherent object layer, and `value_parser` means a registered per-path
    /// parser rejected its value. The opaque rejection is conservative:
    /// [`CsvEnv::map`], [`CsvEnv::filter_map`], and a provider built by
    /// `From<Env>` all hide their transform history, so an injected read
    /// through any of them is refused. A process-backed provider with the same
    /// state reads Figment's iterator directly and is not a failure on that
    /// account.
    ///
    /// `invalid_nesting` has two origins. One is reachable: a scalar parent
    /// and an object child at the same path, such as `APP_DATABASE` and
    /// `APP_DATABASE__HOST`, cannot form one object layer. The other is
    /// defensive: a key that produces a non-object value, which builder
    /// configurations cannot produce because every key is already filtered to
    /// a populated path. Unparsable scalars fall back to strings and absent
    /// variables are simply skipped, so neither is a failure.
    ///
    /// The event never records an environment key, value, prefix, path, or raw
    /// provider error. The returned error is the original Figment error,
    /// unchanged, and it can contain the offending key. A panic raised by a
    /// caller-supplied `map`, `filter_map`, or value parser unwinds through
    /// this method without a terminal event, leaving only the attempt event.
    fn data(&self) -> Result<Map<Profile, Dict>, Error> {
        let is_injected = self.options.source.is_some();
        if is_injected {
            merge_telemetry::csv_env_injected_started();
        } else {
            merge_telemetry::csv_env_process_started();
        }

        match self.collect_data() {
            Ok(data) => {
                if is_injected {
                    merge_telemetry::csv_env_injected_succeeded();
                } else {
                    merge_telemetry::csv_env_process_succeeded();
                }
                Ok(data)
            }
            Err(failure) => {
                merge_telemetry::csv_env_failed(is_injected, failure.kind);
                Err(failure.into_error())
            }
        }
    }
}

impl From<Env> for CsvEnv {
    /// Wrap a preconfigured Figment provider without assuming its transform history.
    ///
    /// Figment stores arbitrary key closures opaquely, so injected loading is
    /// conservatively rejected for this conversion while process behaviour is
    /// preserved unchanged.
    fn from(inner: Env) -> Self {
        let mut provider = Self::new(inner, None);
        provider.options.key_transform = KeyTransform::Opaque;
        provider
    }
}

impl Deref for CsvEnv {
    type Target = Env;

    /// Expose the inner provider for process-backed compatibility operations.
    ///
    /// Callers that configure it through the dereferenced `Env` may introduce
    /// opaque transforms, so injected use remains guarded by [`Self::with_source`].
    fn deref(&self) -> &Env {
        &self.inner
    }
}

#[cfg(test)]
mod tests;
