//! Decode documentation IR at the binary's cache and generation boundary.

use crate::schema::DocMetadata;
use std::fmt;

/// The actual source of the document, including builds after a cache miss.
pub(crate) enum IrInput {
    /// A hit on the bridge cache.
    Cached(String),
    /// Fresh output from the bridge.
    Generated(String),
}

/// Keep the original error for inspection without printing its input value.
#[derive(thiserror::Error)]
#[error("invalid {origin} IR at {path} (line {line}, column {column})",
    line = .source.line(), column = .source.column())]
pub(crate) struct DecodeError {
    /// Fixed label for the document source.
    origin: &'static str,
    /// Structural location inside the document.
    path: String,
    /// May quote private input and must stay out of user-facing diagnostics.
    source: serde_json::Error,
}

// Rust's termination handler formats a returned error with Debug.
impl fmt::Debug for DecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

impl IrInput {
    /// Decode exactly one document, identifying errors such as `fields[0].required`.
    pub(crate) fn decode(self) -> Result<DocMetadata, DecodeError> {
        let (origin, text) = match self {
            Self::Cached(text) => ("cached", text),
            Self::Generated(text) => ("generated", text),
        };
        let mut decoder = serde_json::Deserializer::from_str(&text);
        let metadata =
            serde_path_to_error::deserialize(&mut decoder).map_err(|error| DecodeError {
                origin,
                path: if error.inner().is_data() {
                    error.path().to_string()
                } else {
                    ".".to_owned()
                },
                source: error.into_inner(),
            })?;
        decoder.end().map_err(|source| DecodeError {
            origin,
            path: ".".to_owned(),
            source,
        })?;
        Ok(metadata)
    }
}

#[cfg(test)]
mod tests {
    //! Check complete consumption and safe diagnostics on both input routes.

    use super::IrInput;
    use anyhow::{Result, ensure};
    use rstest::rstest;
    use std::error::Error;

    const LEGACY: &str = r#"{
        "ir_version":"2.0","app_name":"demo","about_id":"demo.about",
        "fields":[],"subcommands":[],
        "sections":{"headings_ids":{"name":"","synopsis":"","description":"",
        "options":"","environment":"","files":"","precedence":"","exit_status":"",
        "examples":"","see_also":""},"examples":[],"links":[],"notes":[]}
    }"#;

    #[rstest]
    #[case::nested(
        r#"{"subcommands":[{"fields":[{"required":"private-sentinel"}]}]}"#,
        "subcommands[0].fields[0].required"
    )]
    #[case::renamed_enum(
        r#"{"behaviour":{"interaction":"private-sentinel"}}"#,
        "behaviour.interaction"
    )]
    #[case::syntax("{", ".")]
    fn generated_error_preserves_location_and_cause(
        #[case] input: &str,
        #[case] path: &str,
    ) -> Result<()> {
        let error = IrInput::Generated(input.to_owned())
            .decode()
            .expect_err("invalid IR");
        ensure!(error.path == path, "expected {path}, got {error}");
        let cause = error
            .source()
            .and_then(|e| e.downcast_ref::<serde_json::Error>());
        ensure!(
            cause.is_some_and(|e| e.line() == 1 && e.column() > 0),
            "lost JSON location"
        );
        for rendered in [error.to_string(), format!("{error:?}")] {
            ensure!(rendered.contains("generated") && rendered.contains("line 1, column"));
            ensure!(!rendered.contains("private-sentinel"), "value leaked");
        }
        Ok(())
    }

    #[test]
    fn legacy_document_accepts_only_trailing_whitespace() -> Result<()> {
        let doc = IrInput::Cached(format!("{LEGACY} \n")).decode()?;
        ensure!(doc.app_name == "demo" && doc.behaviour.is_none());
        let error = IrInput::Cached(format!("{LEGACY} {{}}"))
            .decode()
            .expect_err("second document");
        ensure!(error.source.is_syntax() && error.origin == "cached");
        Ok(())
    }
}
