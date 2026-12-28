//! Fixture command surface for the off-policy vocabulary rules.
//!
//! The surface is deliberately off policy in the five ways the rule detects,
//! and deliberately silent in the way the design leaves to the project:
//!
//! - the leaf commands are named `info` and `ls`;
//! - `export` declares `--format` with the capitalized `enum(Json, Yaml)`
//!   override, which exercises the case-insensitive value comparison through
//!   the real derive rather than a hand-built context;
//! - `info` declares `--output` with clap values and no override;
//! - `export` declares `--skip-confirmations`;
//! - `export` declares `--output` as a path, which must earn no finding.
//!
//! The capitalisation is the point: the override records the author's spelling
//! verbatim, so a rule that compared values exactly would miss this fixture.

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};
use ortho_config::{OrthoConfig, OrthoConfigSubcommandDocs};
use serde::{Deserialize, Serialize};

/// Output encoding offered by the vocabulary fixture's export command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, ValueEnum)]
pub enum ExportFormat {
    /// Machine-readable JSON.
    Json,
    /// YAML.
    #[default]
    Yaml,
}

/// Root configuration for the off-policy vocabulary scenarios.
#[derive(Debug, Default, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "VOCABULARY_FIXTURE")]
pub struct VocabularyFixtureConfig {
    /// Command to run.
    #[serde(skip)]
    #[command(subcommand)]
    pub command: VocabularyFixtureCommand,
}

/// Commands offered by [`VocabularyFixtureConfig`].
#[derive(Debug, Clone, PartialEq, Eq, Subcommand, OrthoConfigSubcommandDocs)]
pub enum VocabularyFixtureCommand {
    /// Show one widget.
    #[command(name = "info")]
    Info(InfoCommand),
    /// List widgets.
    #[command(name = "ls")]
    Ls(LsCommand),
    /// Export widgets.
    #[command(name = "export")]
    Export(ExportCommand),
}

impl Default for VocabularyFixtureCommand {
    fn default() -> Self {
        Self::Info(InfoCommand::default())
    }
}

/// Options for the `info` command exercise automatic value discovery.
#[derive(Debug, Default, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "VOCABULARY_FIXTURE")]
pub struct InfoCommand {
    /// Output encoding.
    #[arg(long)]
    pub output: Option<ExportFormat>,
}

/// Options for the `ls` command: none, so the finding is the verb alone.
#[derive(Debug, Default, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "VOCABULARY_FIXTURE")]
pub struct LsCommand {}

/// Options for the `export` command.
#[derive(Debug, Default, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "VOCABULARY_FIXTURE")]
pub struct ExportCommand {
    /// Output encoding.
    #[arg(long)]
    #[ortho_config(default = ExportFormat::Yaml, value(type = "enum(Json, Yaml)"))]
    pub format: ExportFormat,

    /// Destination path for the exported widgets.
    #[arg(long)]
    pub output: Option<PathBuf>,

    /// Proceed without asking for confirmation.
    #[arg(long)]
    #[ortho_config(default = false)]
    pub skip_confirmations: bool,
}
