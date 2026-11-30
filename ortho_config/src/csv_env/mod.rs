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
    value::{Dict, Map},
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

    /// Build the provider data after the caller has recorded its source choice.
    ///
    /// Keeping collection separate from telemetry guarantees exactly one
    /// terminal event for either source path, including early provider errors.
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
            let Some(nested) = nest(k.as_str(), value).into_dict() else {
                return Err(CollectError::from_message(format!(
                    "environment key `{k}` produced a non-object value"
                )));
            };
            dict = merge_dicts(dict, nested).map_err(|error| {
                CollectError::new(CsvEnvFailure::InvalidNesting, *error)
            })?;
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
    /// The event records source selection and the terminal outcome, never an
    /// environment key, value, prefix, or raw provider error.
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
mod tests {
    //! Unit tests for CSV environment-variable parsing.

    use super::*;
    use figment::value::{Tag, Value};
    use rstest::rstest;

    #[rstest]
    #[case("true", Value::Bool(Tag::Default, true))]
    #[case("false", Value::Bool(Tag::Default, false))]
    #[case("TRUE", Value::Bool(Tag::Default, true))]
    #[case("FALSE", Value::Bool(Tag::Default, false))]
    #[case("True", Value::Bool(Tag::Default, true))]
    #[case("False", Value::Bool(Tag::Default, false))]
    fn parse_scalar_handles_boolean_strings(#[case] input: &str, #[case] expected: Value) {
        assert_eq!(CsvEnv::parse_scalar(input), expected);
    }

    #[rstest]
    #[case("hello")]
    #[case("some_value")]
    fn parse_scalar_falls_back_to_string(#[case] input: &str) {
        assert_eq!(CsvEnv::parse_scalar(input), Value::from(input.to_owned()));
    }
}
