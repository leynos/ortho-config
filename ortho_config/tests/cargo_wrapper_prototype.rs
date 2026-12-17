//! Disposable prototype for roadmap item 8.3.3.
//!
//! Roadmap item 8.3.3 asks whether an `#[ortho_config(cargo_subcommand = …,
//! cargo_bin = …)]` attribute should generate a Cargo external-subcommand
//! wrapper. This target answers with measured evidence: it expands each
//! candidate by hand, drives the real `clap` parser with the argv shapes Cargo
//! produces, and compares each candidate against the shape the consuming tool
//! writes today.
//!
//! Governed by
//! `docs/execplans/8-3-3-evaluate-cargo-subcommand-wrappers-macro-attribute.md`.
//! EP-M2 deletes the target rather than promoting it, so nothing here is
//! product code, but it must pass every repository gate while it exists.

#[path = "cargo_wrapper_prototype/stand_in.rs"]
mod stand_in;

#[path = "cargo_wrapper_prototype/shapes.rs"]
mod shapes;

#[path = "cargo_wrapper_prototype/tables.rs"]
mod tables;
