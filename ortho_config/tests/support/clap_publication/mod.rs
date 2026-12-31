//! Pre-publication identity and inventory helpers for the clap coverage gate.
//!
//! ADR-0033 keeps the gate test-only and workspace-scoped, and requires that
//! every refusal names the check that failed. This module therefore keeps the
//! gate's decisions out of the test body: `lock` parses and selects from
//! `Cargo.lock`, `identity` holds the reviewed identities and the metadata
//! cross-checks, `source` locates and counts `ErrorKind`, `library` settles
//! which file Cargo compiles as the crate root, `reachability` proves which
//! module files the compiler compiles with the root, `audit` holds the
//! attribute and declaration-shape refusals, `expansion` bounds the attribute
//! paths whose procedural expansion the walk cannot read, `imports` records the
//! `use` bindings the item-macro audit has to resolve, `macros` holds the
//! item-macro refusals, `tokens` reads the rendered token streams they inspect,
//! `transcription_attrs` bounds the attributes a transcription applies,
//! `symlinks` stages the trees that prove which symlinks the walk may ignore and
//! which it must refuse, `staged` owns the temporary module trees shared by
//! generated controls and symlink probes, `generated_trees` holds the named
//! catalogue controls and generated chains, `module_tree` holds the trees
//! proving which module shapes the walk follows and which it refuses, and
//! `files` confines the reads to capability handles.
//! `tests/clap_error_coverage.rs` wires them together in the published order:
//! metadata, lock, identity, edge, count.

mod audit;
mod bindings;
mod expansion;
mod files;
mod glob_classification;
mod glob_exports;
mod identity;
mod imports;
mod inert;
mod library;
mod lock;
mod macro_transcriptions;
mod macros;
mod reachability;
mod source;
mod tokens;
mod transcription_attrs;
mod use_tree;

#[cfg(test)]
mod classes;

#[cfg(test)]
mod controls;

#[cfg(test)]
mod imports_tests;

#[cfg(test)]
mod expansion_shadow_tests;

#[cfg(test)]
mod module_tree;

#[cfg(test)]
mod staged;

#[cfg(test)]
mod generated_trees;

#[cfg(test)]
mod module_tree_macros;

#[cfg(test)]
mod properties;

#[cfg(all(test, unix))]
mod symlinks;

use anyhow::{Result, ensure};

pub(crate) use files::read_text;
pub(crate) use glob_exports::reviewed_glob_supplies_no_inventory;
pub(crate) use identity::{
    REVIEWED_ANSTYLE, REVIEWED_CLAP, REVIEWED_CLAP_BUILDER, load_metadata, ortho_config_package,
    resolved_clap, resolved_clap_builder, resolved_dependency, verify_lock_stage,
    verify_metadata_identity,
};
pub(crate) use source::count_resolved_error_kinds;
pub(crate) use use_tree::REVIEWED_EXTERNAL_GLOBS;

/// Compare the parsed source inventory with the reviewed total.
///
/// The failure text names both numbers and the constant to update, because the
/// only correct repair is a human review of the new `clap_builder` variant.
pub(crate) fn compare_count(parsed: usize, reviewed: usize) -> Result<()> {
    ensure!(
        parsed == reviewed,
        "clap_builder declares {parsed} ErrorKind variants but the reviewed total is {reviewed}; \
         review the change, then update CLAP_ERROR_KIND_COUNT and the matrix together",
    );
    Ok(())
}
