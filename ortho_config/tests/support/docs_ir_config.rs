//! Shared `DocsConfig` for the `docs_ir` test suites.
//!
//! The IR assertions split across `docs_ir.rs`, which checks document-level
//! metadata, and `docs_ir_fields.rs`, which checks per-field metadata. Both
//! describe the same configuration, whose 48-line `#[ortho_config(...)]`
//! attribute names every feature the IR can report. Two copies of that
//! attribute would drift apart the first time a feature was added, so it lives
//! here instead, and each suite keeps its own one-line fixture: `rstest`
//! resolves a fixture by name, and importing one from an ancestor module is
//! both unnecessary and reported as an unused import.

use anyhow::{Result, anyhow};
use ortho_config::OrthoConfig;
use serde::{Deserialize, Serialize};

/// Finds a field by name in the document-level metadata.
///
/// Lives here rather than beside either assertion suite because both the
/// per-field suite and the runtime-agreement submodule of the document-level
/// suite need it, and those are separate integration-test binaries: a private
/// helper in one is not visible to the other.
pub fn field_by_name<'a>(
    metadata: &'a ortho_config::docs::DocMetadata,
    name: &'a str,
) -> Result<&'a ortho_config::docs::FieldMetadata> {
    metadata
        .fields
        .iter()
        .find(|field| field.name == name)
        .ok_or_else(|| anyhow!("missing field {name}"))
}

/// Configuration exercising the metadata surface the IR exposes.
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(
    prefix = "APP",
    discovery(
        app_name = "demo-app",
        env_var = "DEMO_CONFIG",
        config_file_name = "config.yaml",
        config_cli_visible = true,
        config_cli_long = "config"
    ),
    synopsis_id = "demo.synopsis",
    bin_name = "demo-cli",
    headings(options = "demo.headings.options"),
    precedence(order = ["defaults", "file", "env", "cli"], rationale_id = "demo.precedence"),
    windows(
        module_name = "Demo",
        export_aliases = ["demo"],
        include_common_parameters = false,
        split_subcommands = true,
        help_info_uri = "https://example.com/help"
    )
)]
pub struct DocsConfig {
    #[ortho_config(
        help_id = "demo.fields.port.help",
        long_help_id = "demo.fields.port.long_help",
        value(type = "u16"),
        deprecated(note_id = "demo.fields.port.deprecated"),
        required,
        env(name = "DEMO_PORT"),
        file(key_path = "network.port"),
        cli(value_name = "PORT", hide_in_help)
    )]
    port: u16,
    #[serde(rename = "logLevel")]
    log_level: Option<String>,
    #[ortho_config(default = 3)]
    retries: u8,
    verbose: bool,
    /// Uses `serde(default)` but no `ortho_config(default)`; `required` should resolve to `false`.
    #[serde(default)]
    serde_default_only: String,
    /// Collection type without explicit `required`/`default`; collections default to non-required.
    collection_values: Vec<String>,
    /// Non-optional scalar where `resolve_required` would normally infer `required == true`,
    /// but the explicit `required = false` override should win.
    #[ortho_config(required = false)]
    explicitly_not_required: String,
    /// Documents only its long flag, as a handwritten parser with no `-d`
    /// would.
    #[ortho_config(cli_long = "default-target", cli_short = false)]
    long_only: Option<String>,
    /// Documents only its short flag, as a handwritten parser with no
    /// `--compact` would.
    #[ortho_config(cli_long = false)]
    short_only: Option<bool>,
    /// Disables both spellings, which is the configuration-only shape
    /// `skip_cli` already describes.
    #[ortho_config(cli_long = false, cli_short = false, default = Vec::new())]
    no_flag: Vec<String>,
}
