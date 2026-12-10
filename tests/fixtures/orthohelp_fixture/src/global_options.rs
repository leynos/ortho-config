//! Fixture command surface for the global option glossary lint (roadmap 7.1.3).
//!
//! The root type deliberately declares both spellings the rules judge and
//! spellings they must leave alone, so the end-to-end test can observe a real
//! report rather than a hand-built one:
//!
//! - Near misses: `--colour-policy`, `--no-emoji`, `--diag-json`, and a
//!   `--output-format` whose custom enum has no `enum(...)` override.
//! - Boolean policy options: `--progress` and `--accessible`, both reported.
//! - Conforming declarations: `--locale <locale>` and `--quiet`.
//!
//! The nested `render` command carries the other half: a domain `--color` with
//! its own values, an untyped `--columns`, a `--output-format png|webp` that
//! rules structured output out, plus `--no-emoji` and `--accessible` booleans,
//! which are evidence and therefore reported even at that depth.
//!
//! The struct uses two `Option<bool>` fields so its declared booleans stay
//! within Clippy's `max-struct-bools` of three while still covering the
//! optional-boolean projection.

use clap::{Parser, Subcommand, ValueEnum};
use ortho_config::{OrthoConfig, OrthoConfigSubcommandDocs};
use serde::{Deserialize, Serialize};

/// Command surface exercising the global option glossary rules.
#[derive(Debug, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(
    prefix = "GLOBAL_OPTIONS_FIXTURE",
    behaviour(interaction = "non_interactive", mutation = "read_only")
)]
pub struct GlobalOptionsFixtureConfig {
    /// Colour policy under its legacy spelling.
    #[arg(long, value_enum)]
    #[ortho_config(default = ColourChoice::Auto, value(type = "enum(Auto, Always, Never)"))]
    pub colour_policy: ColourChoice,

    /// Report progress as a bare switch.
    #[arg(long)]
    #[ortho_config(default = false)]
    pub progress: bool,

    /// Emit accessible output as a bare switch.
    #[arg(long)]
    #[ortho_config(default = false)]
    pub accessible: bool,

    /// Suppress emoji, optionally.
    #[arg(long)]
    pub no_emoji: Option<bool>,

    /// Emit diagnostics as JSON, optionally.
    #[arg(long)]
    pub diag_json: Option<bool>,

    /// Structured-output format selected by a domain enum.
    #[arg(long, value_enum)]
    #[ortho_config(default = ReportFormat::Yaml)]
    pub output_format: ReportFormat,

    /// Localized human output locale.
    #[arg(long)]
    #[ortho_config(default = String::from("en-US"))]
    pub locale: String,

    /// Suppress diagnostic output.
    #[arg(long)]
    #[ortho_config(default = false)]
    pub quiet: bool,

    /// Selected subcommand.
    #[serde(skip)]
    #[command(subcommand)]
    pub command: GlobalOptionsFixtureCommand,
}

impl Default for GlobalOptionsFixtureConfig {
    fn default() -> Self {
        Self {
            colour_policy: ColourChoice::Auto,
            progress: false,
            accessible: false,
            no_emoji: None,
            diag_json: None,
            output_format: ReportFormat::Yaml,
            locale: String::from("en-US"),
            quiet: false,
            command: GlobalOptionsFixtureCommand::default(),
        }
    }
}

/// Values for the legacy colour-policy option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, ValueEnum)]
pub enum ColourChoice {
    /// Decide from the terminal.
    #[default]
    Auto,
    /// Always colour.
    Always,
    /// Never colour.
    Never,
}

/// Domain report formats, declared without an `enum(...)` override.
///
/// A custom enum without the override reaches agent context as its type name
/// with no values, which is the projection the near-miss evidence rule must
/// treat as no evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, ValueEnum)]
pub enum ReportFormat {
    /// JSON output.
    Json,
    /// YAML output.
    #[default]
    Yaml,
}

/// Subcommands for [`GlobalOptionsFixtureConfig`].
#[derive(Debug, Clone, PartialEq, Eq, Subcommand, OrthoConfigSubcommandDocs)]
pub enum GlobalOptionsFixtureCommand {
    /// Renders a report.
    #[command(name = "render")]
    Render(GlobalOptionsRenderCommand),
}

impl Default for GlobalOptionsFixtureCommand {
    fn default() -> Self {
        Self::Render(GlobalOptionsRenderCommand::default())
    }
}

/// Options for the nested render command.
#[derive(Debug, Default, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(
    prefix = "GLOBAL_OPTIONS_FIXTURE",
    behaviour(interaction = "non_interactive", mutation = "read_only")
)]
pub struct GlobalOptionsRenderCommand {
    /// Suppress emoji for this command.
    #[ortho_config(default = false)]
    pub no_emoji: bool,

    /// Emit accessible output for this command.
    #[ortho_config(default = false)]
    pub accessible: bool,

    /// Domain column selection with no declared values.
    #[ortho_config(default = Vec::new())]
    pub columns: Vec<String>,

    /// Domain colour selection with its own values.
    #[ortho_config(default = PaintColour::Red, value(type = "enum(red, green)"))]
    pub color: PaintColour,

    /// Domain output formats that rule structured output out.
    #[ortho_config(default = ImageFormat::Png, value(type = "enum(png, webp)"))]
    pub output_format: ImageFormat,
}

/// Domain colour values for the render command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, ValueEnum)]
pub enum PaintColour {
    /// Red paint.
    #[default]
    Red,
    /// Green paint.
    Green,
}

/// Domain image formats for the render command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, ValueEnum)]
pub enum ImageFormat {
    /// PNG output.
    #[default]
    Png,
    /// WebP output.
    Webp,
}
