//! Per-path value parsers registered on [`CsvEnv`](super::CsvEnv).
//!
//! [`CsvEnv`](super::CsvEnv) otherwise applies one layer-wide scalar rule to
//! every environment value. A registry lets a consumer keep that default for
//! most fields while giving one named field its own accepted spellings, such
//! as `1` and `0` for a Boolean that also accepts `true` and `false`.
//!
//! The registry is internal: consumers reach it through
//! [`CsvEnv::value_parser`](super::CsvEnv::value_parser).

use super::CsvEnv;
use figment::{error::Error, value::Value};
use std::collections::HashMap;
use std::sync::Arc;
use uncased::{Uncased, UncasedStr};

/// Callback invoked with the raw, untrimmed value of one configuration path.
pub(super) type Parser = dyn Fn(&str) -> Result<Value, Error> + Send + Sync;

/// Cloneable map from normalized configuration paths to parser callbacks.
///
/// Cloning shares the registered callbacks through [`Arc`], so a cloned
/// provider keeps exactly the parsers it had when it was cloned.
#[derive(Clone, Default)]
pub(super) struct ValueParsers {
    /// Parsers keyed case-insensitively by their dotted configuration path.
    entries: HashMap<Uncased<'static>, Arc<Parser>>,
}

impl ValueParsers {
    /// Report whether any parser is registered.
    ///
    /// The empty check lets the provider skip path normalization entirely for
    /// the common case where no parser was configured.
    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Register `parser` for `path`, replacing an earlier registration.
    ///
    /// Registration trims whitespace around each dot component so a caller can
    /// write `" database.enabled "` naturally. A path with an empty dot
    /// component, including the empty path, can never match a collected key and
    /// is ignored rather than registered.
    pub(super) fn insert(&mut self, path: &str, parser: Arc<Parser>) {
        if let Some(normalized) = normalize_registration(path) {
            self.entries.insert(normalized, parser);
        }
    }

    /// Return the parser registered for the emitted key `path`, if any.
    ///
    /// The key is deliberately not trimmed here. Figment trims the whole key
    /// but preserves whitespace inside a dot component, so `database. enabled`
    /// is a distinct path from `database.enabled`; trimming would let a parser
    /// fire for a key the caller never registered.
    pub(super) fn get(&self, path: &str) -> Option<&Arc<Parser>> {
        self.entries.get(UncasedStr::new(path))
    }
}

/// Trim every dot component of a registration path, rejecting empty components.
///
/// A rejected path is deliberately not an error: the builder stays infallible,
/// and no collected key can contain an empty component for the parser to match.
fn normalize_registration(path: &str) -> Option<Uncased<'static>> {
    let mut normalized = String::with_capacity(path.len());
    for (index, component) in path.split('.').enumerate() {
        let trimmed = component.trim();
        if trimmed.is_empty() {
            return None;
        }
        if index > 0 {
            normalized.push('.');
        }
        normalized.push_str(trimmed);
    }
    Some(Uncased::from(normalized))
}

impl CsvEnv {
    /// Parse the value of `path` with `parser` instead of the layer default.
    ///
    /// `path` names a normalized configuration path: the dotted key the
    /// provider emits after its prefix, case, and split transforms, such as
    /// `"flag"` or `"database.enabled"`. Matching is ASCII case-insensitive.
    /// Registration trims whitespace around each component, but lookup compares
    /// the emitted key exactly. Figment trims the whole key yet preserves
    /// whitespace inside a component, so an emitted `"database. enabled"` never
    /// matches a registration for `"database.enabled"`. Registering the same
    /// path again replaces the earlier parser.
    ///
    /// A `path` with an empty component, such as `""` or `"a..b"`, is ignored.
    /// That is a deliberate no-op rather than an error, because no emitted key
    /// can contain an empty component and the builder stays infallible; a typo
    /// in a path therefore registers nothing.
    ///
    /// The parser receives the raw, untrimmed value, so it can reject
    /// surrounding whitespace that the default scalar rule would trim. When it
    /// returns a [`Value`], that value replaces both CSV parsing and the
    /// default scalar rule for that path; every other path keeps the default
    /// behaviour of trimming, recognizing `true`/`false`, and falling back to
    /// numeric and then string parsing. On error, extraction fails with the
    /// offending key path, and for a chained error only its head is attributed.
    ///
    /// This builder applies wherever `CsvEnv` is composed by hand. The
    /// generated `OrthoConfig` loaders build their own environment provider and
    /// offer no derive attribute for it.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use ortho_config::figment::Figment;
    /// use ortho_config::{CsvEnv, MapEnv};
    /// use serde::Deserialize;
    /// use std::sync::Arc;
    ///
    /// fn strict_bool(raw: &str) -> Result<ortho_config::figment::value::Value, ortho_config::figment::Error> {
    ///     match raw {
    ///         "true" | "1" => Ok(true.into()),
    ///         "false" | "0" => Ok(false.into()),
    ///         other => Err(ortho_config::figment::Error::from(format!(
    ///             "`{other}` is not an accepted Boolean spelling"
    ///         ))),
    ///     }
    /// }
    ///
    /// #[derive(Debug, Deserialize)]
    /// struct Flags {
    ///     flag: bool,
    ///     jobs: usize,
    /// }
    ///
    /// let source = Arc::new(
    ///     MapEnv::new()
    ///         .with_var("APP_FLAG", "1")
    ///         .with_var("APP_JOBS", "1"),
    /// );
    /// let provider = CsvEnv::prefixed("APP_")
    ///     .with_source(source)
    ///     .value_parser("flag", strict_bool);
    /// let flags: Flags = Figment::new().merge(provider).extract()?;
    ///
    /// assert!(flags.flag);
    /// assert_eq!(flags.jobs, 1);
    /// # Ok::<(), ortho_config::figment::Error>(())
    /// ```
    #[must_use]
    pub fn value_parser<F>(mut self, path: impl Into<String>, parser: F) -> Self
    where
        F: Fn(&str) -> Result<Value, Error> + Send + Sync + 'static,
    {
        self.options
            .value_parsers
            .insert(&path.into(), Arc::new(parser) as Arc<Parser>);
        self
    }
}

#[cfg(test)]
mod tests {
    //! Unit tests for path normalization and the parser registry.

    use super::*;

    /// A parser that returns its input unchanged.
    fn infallible_parser() -> Arc<Parser> {
        Arc::new(|raw: &str| Ok(Value::from(raw.to_owned())))
    }

    /// Registration trims component padding and matches keys case-insensitively.
    #[test]
    fn registration_normalizes_and_matches_case_insensitively() {
        let mut parsers = ValueParsers::default();
        parsers.insert("  Database . Enabled  ", infallible_parser());

        assert!(
            parsers.get("database.enabled").is_some(),
            "a trimmed, case-folded path must match its registration"
        );
        assert!(
            parsers.get("DATABASE.ENABLED").is_some(),
            "an upper-case key must match its registration"
        );
        assert!(
            parsers.get("database.other").is_none(),
            "an unregistered path must not match"
        );
    }

    /// An emitted key that keeps whitespace inside a component is a distinct
    /// path and must not inherit a registration for its trimmed spelling.
    #[test]
    fn lookup_does_not_trim_inside_an_emitted_component() {
        let mut parsers = ValueParsers::default();
        parsers.insert("database.enabled", infallible_parser());

        assert!(
            parsers.get("database. enabled").is_none(),
            "internal component whitespace must be significant"
        );
        assert!(
            parsers.get(" database.enabled ").is_none(),
            "lookup must not trim an emitted key Figment would keep distinct"
        );
    }

    /// A path with an empty dot component is inert rather than an error.
    #[test]
    fn registration_rejects_empty_components() {
        let mut parsers = ValueParsers::default();
        parsers.insert("", infallible_parser());
        parsers.insert("database..enabled", infallible_parser());
        parsers.insert("   ", infallible_parser());

        assert!(
            parsers.is_empty(),
            "paths with empty components must never be registered"
        );
    }

    /// A later registration for the same path replaces the earlier parser.
    #[test]
    fn later_registration_replaces_the_earlier_parser() {
        let mut parsers = ValueParsers::default();
        parsers.insert("flag", Arc::new(|_: &str| Ok(Value::from("first"))));
        parsers.insert("flag", Arc::new(|_: &str| Ok(Value::from("second"))));

        let parser = parsers.get("flag").expect("the path is registered");
        let parsed = parser("ignored").expect("the replacement parser succeeds");
        assert_eq!(
            parsed,
            Value::from("second"),
            "the later registration must win"
        );
    }
}
