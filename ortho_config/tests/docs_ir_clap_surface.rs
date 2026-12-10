//! Regression tests for documentation metadata that describes clap's surface.
//!
//! Issue #717 reports that a subcommand argument struct deriving both
//! `clap::Parser` and `OrthoConfig` was documented with invented long flags,
//! root-form environment variables and file keys, and a subcommand `about_id`
//! that disagreed with the struct's own `ABOUT_ID`. The tests are split by
//! concern so each module stays well inside the repository's file-size rule.

#[path = "support/docs_ir_clap_surface_fixtures.rs"]
mod fixtures;

#[path = "support/docs_ir_clap_surface_helpers.rs"]
mod helpers;

#[path = "support/docs_ir_clap_surface_identifiers.rs"]
mod identifiers;

#[path = "support/docs_ir_clap_surface_indices.rs"]
mod indices;

#[path = "support/docs_ir_clap_surface_surface.rs"]
mod surface;
