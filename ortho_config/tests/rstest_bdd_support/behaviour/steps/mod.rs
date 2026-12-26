//! Behavioural step modules registered with `rstest-bdd`.

pub mod cargo_steps;
pub mod cli_default_as_absent_steps;
pub mod cli_steps;
pub mod collection_steps;
mod common;
pub mod config_path_steps;
pub mod docs_steps;
pub mod env_steps;
pub mod error_steps;
pub mod extends_depth_steps;
pub mod extends_steps;
pub mod flatten_steps;
pub mod ignore_steps;
pub mod locale_resolver_steps;
pub mod localizer_clap_steps;
pub mod localizer_hidden_steps;
pub mod localizer_steps;
pub mod merge_composer_steps;
pub mod merge_error_steps;
pub mod missing_required_recovery_steps;
pub mod missing_required_steps;
pub mod nested_docs_steps;

mod profile_file;
mod profile_placeholders;
mod profile_sources;

pub mod profiles_steps;

pub mod profiles_steps_assertions;
pub mod subcommand_steps;
mod value_parsing;
