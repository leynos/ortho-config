//! Value parsing for collected `CsvEnv` entries.
//!
//! The default rule parses CSV lists and then scalars. A registered per-path
//! parser replaces both for its own field, and a parser failure is attributed
//! to the full configuration path so Figment's extraction error names the
//! offending key.

use super::CsvEnv;
use crate::merge_telemetry::CsvEnvFailure;
use figment::{error::Error, value::Value};

/// A collection failure paired with its bounded telemetry category.
#[derive(Debug)]
pub(super) struct CollectError {
    /// Category reported to telemetry.
    pub(super) kind: CsvEnvFailure,
    /// Provider error returned from `Provider::data`.
    pub(super) error: Box<Error>,
}

impl CollectError {
    /// Pair an existing provider error with the category that describes it.
    pub(super) fn new(kind: CsvEnvFailure, error: Error) -> Self {
        Self {
            kind,
            error: Box::new(error),
        }
    }

    /// Report an invalid nesting, which is always a provider-level message.
    pub(super) fn from_message(message: String) -> Self {
        Self::new(CsvEnvFailure::InvalidNesting, Error::from(message))
    }

    /// Unwrap the provider error for the `Provider::data` return type.
    pub(super) fn into_error(self) -> Error {
        *self.error
    }
}

impl CsvEnv {
    /// Determine if a value should be parsed as comma-separated rather than
    /// structured data.
    ///
    /// The value is treated as CSV when it contains a comma and does not start
    /// with `[` , `{`, `"` or `'`. This avoids misinterpreting JSON or quoted
    /// strings as lists.
    fn should_parse_as_csv(value: &str) -> bool {
        let trimmed = value.trim();
        trimmed.contains(',') && !matches!(trimmed.chars().next(), Some('[' | '{' | '"' | '\''))
    }

    /// Parse a scalar (non-CSV) string into a [`Value`].
    ///
    /// Handles boolean literals case-insensitively, then falls back to
    /// `serde_json` parsing, and finally treats the input as a plain string.
    pub(super) fn parse_scalar(trimmed: &str) -> Value {
        if trimmed.eq_ignore_ascii_case("true") {
            return true.into();
        }
        if trimmed.eq_ignore_ascii_case("false") {
            return false.into();
        }
        trimmed
            .parse()
            .unwrap_or_else(|_| Value::from(trimmed.to_owned()))
    }

    /// Parse a raw value according to the provider's CSV policy.
    ///
    /// CSV parsing intentionally happens after key transforms, so turning it
    /// off for subcommands changes values only and never key nesting.
    pub(super) fn parse_value(raw: &str, csv: bool) -> Value {
        let trimmed = raw.trim();
        if csv && Self::should_parse_as_csv(trimmed) {
            trimmed
                .split(',')
                .map(|s| Value::from(s.trim().to_owned()))
                .collect::<Vec<_>>()
                .into()
        } else {
            Self::parse_scalar(trimmed)
        }
    }

    /// Parse one collected entry, preferring a registered parser for its path.
    ///
    /// The parser receives `raw` exactly as the source supplied it, so a strict
    /// parser can reject whitespace the default rule would trim. A parser
    /// failure is attributed to the full dotted key, which Figment would
    /// otherwise report only relative to the leaf.
    pub(super) fn parse_entry_value(&self, key: &str, raw: &str) -> Result<Value, CollectError> {
        let csv = self.options.csv.is_enabled();
        if self.options.value_parsers.is_empty() {
            return Ok(Self::parse_value(raw, csv));
        }
        self.options.value_parsers.get(key).map_or_else(
            || Ok(Self::parse_value(raw, csv)),
            |parser| {
                parser(raw).map_err(|error| {
                    CollectError::new(CsvEnvFailure::ValueParser, prefix_path(error, key))
                })
            },
        )
    }
}

/// Prepend the non-empty components of `key` to an error's reported path.
///
/// Figment resolves a provider error against the extraction root, so without
/// this the error would name only the leaf the parser itself chose. The
/// error's own relative suffix is preserved, and a chained error's later
/// entries keep their own paths because only the head is attributed.
fn prefix_path(mut error: Error, key: &str) -> Error {
    let mut path: Vec<String> = key
        .split('.')
        .filter(|component| !component.is_empty())
        .map(str::to_owned)
        .collect();
    path.append(&mut error.path);
    error.path = path;
    error
}

#[cfg(test)]
mod tests {
    //! Unit tests for CSV, scalar, and registered-parser value parsing.

    use super::*;
    use crate::CsvEnv;
    use figment::value::Tag;
    use rstest::rstest;

    /// A registered parser overrides CSV splitting for its own path only.
    #[test]
    fn registered_parser_replaces_csv_splitting() {
        let provider =
            CsvEnv::raw().value_parser("values", |raw: &str| Ok(Value::from(raw.to_owned())));
        let parsed = provider
            .parse_entry_value("values", "one,two")
            .expect("the registered parser must succeed");

        assert_eq!(
            parsed,
            Value::from(String::from("one,two")),
            "the registered parser must receive the whole comma-containing value"
        );
    }

    /// The default rule still applies to a path with no registration.
    #[rstest]
    #[case("TRUE", Value::Bool(Tag::Default, true))]
    #[case("7", Value::from(7_u64))]
    fn unregistered_paths_keep_the_default_rule(#[case] raw: &str, #[case] expected: Value) {
        let provider = CsvEnv::raw().value_parser("flag", |_: &str| Ok(Value::from("unused")));
        let parsed = provider
            .parse_entry_value("other", raw)
            .expect("the default rule must not fail");

        assert_eq!(
            parsed, expected,
            "the default scalar rule must be unchanged"
        );
    }

    /// A parser failure names the full key path and the parser category.
    #[test]
    fn parser_failure_carries_the_key_path_and_category() {
        let provider = CsvEnv::raw().value_parser("database.enabled", |raw: &str| {
            Err(Error::from(format!("rejected `{raw}`")))
        });
        let failure = provider
            .parse_entry_value("database.enabled", " 1")
            .expect_err("a strict parser must reject the value");

        assert!(
            matches!(failure.kind, CsvEnvFailure::ValueParser),
            "a parser failure must be categorised separately"
        );
        assert_eq!(
            failure.error.path,
            vec![String::from("database"), String::from("enabled")],
            "the error must name the offending key path"
        );
    }

    /// An error that already carries a path keeps its suffix after the key.
    #[test]
    fn parser_error_keeps_its_relative_suffix() {
        let error = prefix_path(
            Error::from("bad").with_path("inner.leaf"),
            "database.enabled",
        );

        assert_eq!(
            error.path,
            vec!["database", "enabled", "inner", "leaf"],
            "the key prefix must precede the parser's own path"
        );
    }

    /// A registered parser receives the value untrimmed.
    #[test]
    fn registered_parser_receives_untrimmed_values() {
        let provider =
            CsvEnv::raw().value_parser("flag", |raw: &str| Ok(Value::from(raw.len().to_string())));
        let parsed = provider
            .parse_entry_value("flag", " 1 ")
            .expect("the parser counts characters and cannot fail");

        assert_eq!(
            parsed,
            Value::from(String::from("3")),
            "the parser must see the surrounding whitespace"
        );
    }
}
