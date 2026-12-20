//! Format-specific parsing utilities for configuration files.

use crate::OrthoResult;

use figment::Figment;
#[cfg(any(feature = "toml", feature = "json5"))]
use figment::providers::Format;
#[cfg(feature = "toml")]
use figment::providers::Toml;
#[cfg(feature = "json5")]
use figment_json5::Json5;

use std::path::Path;

use super::error::file_error;
#[cfg(feature = "yaml")]
use super::yaml::SaphyrYaml;

/// Parse configuration data according to the file extension.
///
/// Supported formats are JSON5, YAML and TOML. The corresponding Cargo
/// features must be enabled for those formats to be parsed.
///
/// # Errors
///
/// Returns an [`crate::OrthoError`] if the file contents fail to parse or if the
/// required feature is disabled.
pub(super) fn parse_config_by_format(path: &Path, data: &str) -> OrthoResult<Figment> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match (ext.as_deref(), data) {
        #[cfg(feature = "json5")]
        (Some("json" | "json5"), text) => Ok(Figment::from(Json5::string(text))),
        #[cfg(not(feature = "json5"))]
        (Some("json" | "json5"), _) => Err(file_error(
            path,
            std::io::Error::other(
                "json5 feature disabled: enable the 'json5' feature to support this file format",
            ),
        )),
        #[cfg(feature = "yaml")]
        (Some("yaml" | "yml"), text) => {
            let utf8_path =
                camino::Utf8PathBuf::from_path_buf(path.to_path_buf()).unwrap_or_else(|pathbuf| {
                    camino::Utf8PathBuf::from(pathbuf.to_string_lossy().into_owned())
                });
            Ok(Figment::from(SaphyrYaml::string(utf8_path, text)))
        }
        #[cfg(not(feature = "yaml"))]
        (Some("yaml" | "yml"), _) => Err(file_error(
            path,
            std::io::Error::other(
                "yaml feature disabled: enable the 'yaml' feature to support this file format",
            ),
        )),
        #[cfg(feature = "toml")]
        (_, text) => {
            // Validate first to preserve the offending file's path.
            toml::from_str::<toml::Value>(text).map_err(|e| file_error(path, e))?;
            Ok(Figment::from(Toml::string(text)))
        }
        #[cfg(not(feature = "toml"))]
        _ => Err(file_error(
            path,
            std::io::Error::other(
                "toml feature disabled: enable the 'toml' feature to support this file format",
            ),
        )),
    }
}
