//! Durable negative controls for the publication gate.
//!
//! ADR-0033 requires each refusal to be demonstrated against a committed
//! fixture, so these tests are ordinary unit tests over
//! `tests/fixtures/clap_publication/` rather than mutations of the real lock or
//! registry cache. Every control asserts the reason for the failure, not merely
//! that a failure happened: a gate that refused everything would still fail the
//! supportive cases above them.

use anyhow::{Context, Result, ensure};
use camino::{Utf8Path, Utf8PathBuf};
use cargo_metadata::{Metadata, Package, Target};
use rstest::rstest;

use super::compare_count;
use super::files::read_text;
use super::identity::{
    REVIEWED_ANSTYLE, REVIEWED_CLAP, REVIEWED_CLAP_BUILDER, ReviewedPackage, resolved_dependency,
    verify_lock_edge, verify_lock_identity, verify_lock_stage, verify_metadata_identity,
};
use super::library::unique_library_root;
use super::lock::{Lockfile, select_unique};
use super::source::count_error_kind_variants;
use crate::clap_reviewed::CLAP_ERROR_KIND_COUNT;

/// The directory holding the committed gate fixtures.
pub(super) fn fixture_root() -> Utf8PathBuf {
    Utf8Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/clap_publication")
}

/// Read one fixture as UTF-8 text.
fn read_fixture(relative: &str) -> Result<String> {
    read_text(&fixture_root().join(relative))
}

/// Deserialise one committed `cargo metadata` target list.
fn read_targets(relative: &str) -> Result<Vec<Target>> {
    serde_json::from_str(&read_fixture(relative)?)
        .with_context(|| format!("parse {relative} as cargo metadata targets"))
}

/// The refusal message, or an empty string when the check passed.
pub(super) fn refusal(result: Result<()>) -> String {
    match result {
        Ok(()) => String::new(),
        Err(error) => error.to_string(),
    }
}

/// Fail unless the refusal names the expected reason.
///
/// These tests return `Result`, so they report with `ensure!` rather than
/// `assert!`: the workspace denies panics inside `Result`-returning functions.
pub(super) fn ensure_refusal(message: &str, expected: &str) -> Result<()> {
    ensure!(
        message.contains(expected),
        "{message:?} should name {expected:?}",
    );
    Ok(())
}

/// The supported lock satisfies both reviewed identities.
#[test]
fn supported_lock_matches_the_reviewed_identities() -> Result<()> {
    let lock = Lockfile::parse(&read_fixture("supported/Cargo.lock")?)?;
    let facade = select_unique(lock.packages(), REVIEWED_CLAP.name)?;
    let builder = select_unique(lock.packages(), REVIEWED_CLAP_BUILDER.name)?;

    verify_lock_identity(facade, &REVIEWED_CLAP)?;
    verify_lock_identity(builder, &REVIEWED_CLAP_BUILDER)?;
    Ok(())
}

/// The supported lock records exactly one facade edge.
#[test]
fn supported_lock_has_one_facade_edge() -> Result<()> {
    let lock = Lockfile::parse(&read_fixture("supported/Cargo.lock")?)?;
    let facade = select_unique(lock.packages(), REVIEWED_CLAP.name)?;

    verify_lock_edge(facade)
}

/// A `clap` from anywhere but the registry is refused.
#[test]
fn lock_source_drift_is_refused() -> Result<()> {
    let lock = Lockfile::parse(&read_fixture("source_drift/Cargo.lock")?)?;
    let facade = select_unique(lock.packages(), REVIEWED_CLAP.name)?;

    let message = refusal(verify_lock_identity(facade, &REVIEWED_CLAP));
    ensure_refusal(&message, "reviewed source")
}

/// Another release, or another checksum, is accepted: only the count and the
/// registry identity are held (ADR-0033, amended 2027-01-01).
#[rstest]
#[case::another_version("unknown_identity")]
#[case::another_checksum("checksum_drift")]
fn another_release_is_accepted(#[case] fixture: &str) -> Result<()> {
    let lock = Lockfile::parse(&read_fixture(&format!("{fixture}/Cargo.lock"))?)?;
    let facade = select_unique(lock.packages(), REVIEWED_CLAP.name)?;

    verify_lock_identity(facade, &REVIEWED_CLAP)
}

/// The lock stage the gate runs accepts a later release of all three crates.
///
/// Versions and checksums are changed together, and the resolved versions match
/// the lock, as they would after a routine update.
#[test]
fn a_later_release_passes_the_lock_stage() -> Result<()> {
    let mut later = read_fixture("lock/reviewed_stage.lock")?
        .replace("\"4.6.7\"", "\"9.9.9\"")
        .replace("\"1.0.14\"", "\"9.0.0\"");
    let checksums: Vec<String> = later
        .lines()
        .filter(|line| line.starts_with("checksum = "))
        .map(str::to_owned)
        .collect();
    for checksum in checksums {
        later = later.replace(&checksum, &format!("checksum = \"{}\"", "0".repeat(64)));
    }

    verify_lock_stage(
        &later,
        &[
            (REVIEWED_CLAP.name, "9.9.9"),
            (REVIEWED_CLAP_BUILDER.name, "9.9.9"),
            (REVIEWED_ANSTYLE.name, "9.0.0"),
        ],
    )
}

/// The metadata check the gate runs accepts a later release of each crate.
#[rstest]
#[case::clap(&REVIEWED_CLAP)]
#[case::clap_builder(&REVIEWED_CLAP_BUILDER)]
#[case::anstyle(&REVIEWED_ANSTYLE)]
fn a_later_release_passes_the_metadata_check(#[case] reviewed: &ReviewedPackage) -> Result<()> {
    let package: Package = serde_json::from_value(serde_json::json!({
        "name": reviewed.name,
        "version": "9.9.9",
        "id": "later-release",
        "source": reviewed.source,
        "targets": [],
        "features": {},
        "dependencies": [],
        "manifest_path": "/later/Cargo.toml",
    }))?;

    verify_metadata_identity(&package, reviewed)
}

/// A lock that lost the builder edge fails, naming the missing dependency.
#[test]
fn missing_facade_edge_fails_the_edge_check() -> Result<()> {
    let lock = Lockfile::parse(&read_fixture("missing_facade_edge/Cargo.lock")?)?;
    let facade = select_unique(lock.packages(), REVIEWED_CLAP.name)?;

    let message = refusal(verify_lock_edge(facade));
    ensure_refusal(&message, "records no clap_builder dependency")
}

/// Two builder versions fail selection rather than choosing one.
#[test]
fn ambiguous_builder_fails_selection() -> Result<()> {
    let lock = Lockfile::parse(&read_fixture("ambiguous_builder/Cargo.lock")?)?;

    let error = refusal(select_unique(lock.packages(), REVIEWED_CLAP_BUILDER.name).map(|_| ()));
    ensure_refusal(&error, "more than one package named")
}

/// The reviewed synthetic source agrees with the reviewed total.
#[test]
fn reviewed_source_agrees_with_the_reviewed_total() -> Result<()> {
    let source = read_fixture("sources/error_kind_reviewed.rs")?;
    let origin = Utf8Path::new("sources/error_kind_reviewed.rs");

    let parsed = count_error_kind_variants(&source, origin)?;
    ensure!(
        parsed == CLAP_ERROR_KIND_COUNT,
        "the reviewed fixture parses {parsed} variants",
    );
    compare_count(parsed, CLAP_ERROR_KIND_COUNT)
}

/// A source with two fewer variants fails the comparison, not the parse.
#[test]
fn drifted_source_fails_the_count_comparison() -> Result<()> {
    let source = read_fixture("sources/error_kind_fifteen.rs")?;
    let origin = Utf8Path::new("sources/error_kind_fifteen.rs");

    let parsed = count_error_kind_variants(&source, origin)?;
    ensure!(
        parsed == 15,
        "the fixture should parse with fifteen variants, found {parsed}",
    );
    let message = refusal(compare_count(parsed, CLAP_ERROR_KIND_COUNT));
    let expected = format!("reviewed total is {CLAP_ERROR_KIND_COUNT}");
    ensure_refusal(&message, &expected)
}

/// A feature-gated variant is refused rather than counted or skipped.
#[test]
fn cfg_gated_variant_is_refused() -> Result<()> {
    let source = read_fixture("sources/error_kind_cfg.rs")?;
    let origin = Utf8Path::new("sources/error_kind_cfg.rs");

    let error = refusal(count_error_kind_variants(&source, origin).map(|_| ()));
    ensure_refusal(&error, "conditionally compiles")
}

/// A truncated enum is refused as a parse error.
#[test]
fn malformed_source_is_refused() -> Result<()> {
    let source = read_fixture("sources/error_kind_malformed.txt")?;
    let origin = Utf8Path::new("sources/error_kind_malformed.txt");

    let error = refusal(count_error_kind_variants(&source, origin).map(|_| ()));
    ensure_refusal(&error, "should be valid Rust")
}

/// Two definitions of the same name are refused as ambiguous.
#[test]
fn duplicate_definitions_are_refused() -> Result<()> {
    let source = read_fixture("sources/two_error_kinds.rs")?;
    let origin = Utf8Path::new("sources/two_error_kinds.rs");

    let error = refusal(count_error_kind_variants(&source, origin).map(|_| ()));
    ensure_refusal(&error, "more than one top-level ErrorKind")
}

/// A file with no definition fails only when it is the expected location.
#[test]
fn file_without_a_definition_is_refused() -> Result<()> {
    let source = read_fixture("sources/no_error_kind.rs")?;
    let origin = Utf8Path::new("sources/no_error_kind.rs");

    let error = refusal(count_error_kind_variants(&source, origin).map(|_| ()));
    ensure_refusal(&error, "declares no top-level ErrorKind")
}

/// The crate root comes from the reported targets, not from their shape.
///
/// The fixture also lists a `custom-build` and a `proc-macro` target, so this
/// distinguishes the library filter from "take the last target" as well as from
/// the `src/lib.rs` default.
#[test]
fn reported_library_root_is_selected_from_the_targets() -> Result<()> {
    let targets = read_targets("targets/library_beside_other_targets.json")?;

    let root = unique_library_root(&targets)?;
    ensure!(
        root == Utf8Path::new("lib/entry.rs"),
        "{root} should be the reported library root",
    );
    Ok(())
}

/// A package that reports no library target is refused, not counted.
#[test]
fn package_without_a_library_target_is_refused() -> Result<()> {
    let targets = read_targets("targets/no_library.json")?;

    let error = refusal(unique_library_root(&targets).map(|_| ()));
    ensure_refusal(&error, "no library target")
}

/// Two library targets are refused, whichever library kinds they use.
#[test]
fn two_library_targets_are_refused() -> Result<()> {
    let targets = read_targets("targets/two_libraries.json")?;

    let error = refusal(unique_library_root(&targets).map(|_| ()));
    ensure_refusal(&error, "2 library targets")
}

/// A glob crate from another source is refused by the gate's own lock stage.
///
/// This drives [`verify_lock_stage`], the function the gate calls, rather than
/// the identity helper beside it: a lock identical to the reviewed one except
/// for the glob crate's source must be refused, and the unchanged lock must
/// pass. Removing the stage's glob check fails this.
#[test]
fn changed_glob_source_is_refused_by_the_lock_stage() -> Result<()> {
    let reviewed = read_fixture("lock/reviewed_stage.lock")?;
    let resolved = [
        (REVIEWED_CLAP.name, "4.6.7"),
        (REVIEWED_CLAP_BUILDER.name, "4.6.7"),
        (REVIEWED_ANSTYLE.name, "1.0.14"),
    ];
    verify_lock_stage(&reviewed, &resolved)?;

    let (before, glob_entry) = reviewed
        .split_once("name = \"anstyle\"")
        .context("the fixture lock should carry the glob crate")?;
    let overridden = glob_entry.replacen(REVIEWED_ANSTYLE.source, "git+https://example.invalid", 1);
    let drifted = format!("{before}name = \"anstyle\"{overridden}");
    ensure!(
        drifted != reviewed,
        "the fixture lock should carry the reviewed glob source",
    );
    let error = refusal(verify_lock_stage(&drifted, &resolved));
    ensure_refusal(&error, "reviewed source")
}

/// A renamed graph edge is resolved by its binding, not its package name.
///
/// This drives the gate's own resolution path rather than the predicate beside
/// it. The synthetic graph has two normal edges: one binds the name `anstyle`
/// to a package called `other`, the other binds the package actually called
/// `anstyle` under a different name. Resolution must select `other`, and the
/// identity check must refuse it as unreviewed. A matcher that accepted either
/// the edge binding or the package name would find two candidates and fail.
#[test]
fn renamed_edge_resolves_through_its_binding() -> Result<()> {
    let metadata: Metadata = serde_json::from_str(&read_fixture("metadata/renamed_edge.json")?)?;
    let builder = find_package(&metadata, "clap_builder")?;

    let selected = resolved_dependency(&metadata, builder, REVIEWED_ANSTYLE.name)?;
    ensure!(
        selected.name == "other",
        "the binding should select the package it names, found {}",
        selected.name,
    );
    let error = refusal(verify_metadata_identity(selected, &REVIEWED_ANSTYLE));
    ensure_refusal(&error, "reviewed")
}

/// The one package in a synthetic graph with this name.
fn find_package<'a>(metadata: &'a Metadata, name: &str) -> Result<&'a Package> {
    let mut matches = metadata
        .packages
        .iter()
        .filter(|package| package.name == name);
    let found = matches
        .next()
        .with_context(|| format!("no {name} package"))?;
    ensure!(matches.next().is_none(), "more than one {name} package");
    Ok(found)
}
