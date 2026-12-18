//! End-to-end coverage for opt-in identifier artefact emission.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use serde_json::Value;
use serial_test::serial;

#[path = "documentation_examples/cargo_environment.rs"]
mod cargo_environment;
#[path = "documentation_examples/identifier_artefact_e2e_support.rs"]
mod identifier_artefact_e2e_support;
#[path = "documentation_examples/identifier_artefact_lease_cargo_build_tests.rs"]
mod identifier_artefact_lease_cargo_build_tests;
#[path = "documentation_examples/identifier_artefact_lease_inheritance_tests.rs"]
mod identifier_artefact_lease_inheritance_tests;
#[path = "documentation_examples/identifier_artefact_lease_support.rs"]
mod identifier_artefact_lease_support;
#[cfg(any(
    windows,
    target_os = "linux",
    target_os = "android",
    target_os = "freebsd",
    target_os = "haiku",
    target_os = "macos"
))]
#[path = "documentation_examples/identifier_artefact_lease_teardown_tests.rs"]
mod identifier_artefact_lease_teardown_tests;
#[path = "documentation_examples/identifier_artefact_lease_termination_tests.rs"]
mod identifier_artefact_lease_termination_tests;
#[path = "documentation_examples/identifier_artefact_lease_tests.rs"]
mod identifier_artefact_lease_tests;
#[cfg(any(
    windows,
    target_os = "linux",
    target_os = "android",
    target_os = "freebsd",
    target_os = "haiku",
    target_os = "macos"
))]
#[path = "documentation_examples/process_liveness.rs"]
mod process_liveness;
#[path = "documentation_examples/process_runner_build_support.rs"]
mod process_runner;
#[path = "documentation_examples/scenario.rs"]
mod scenario;

use identifier_artefact_e2e_support::{
    artefact, artefact_path, build_fixture, clean_fixture, fixture_cargo,
};

fn string_field<'a>(entry: &'a Value, key: &str, id: &str) -> Result<&'a str> {
    entry
        .get(key)
        .and_then(Value::as_str)
        .with_context(|| format!("entry {id} must have a string `{key}`"))
}

/// Verifies every entry carries the complete, well-formed schema.
///
/// Existence-only checks would accept an artefact whose entries had lost their
/// `kind`, provenance, or field ownership; each field is asserted directly so
/// a partial emission is a hard failure.
fn assert_entries_are_well_formed(entries: &[Value]) -> Result<()> {
    ensure!(!entries.is_empty(), "artefact must contain entries");
    for entry in entries {
        let id = string_field(entry, "id", "<unknown>")?;
        string_field(entry, "kind", id)?;
        string_field(entry, "type", id)?;
        ensure!(
            entry.get("path_scope").and_then(Value::as_str) == Some("standalone"),
            "entry {id} should have standalone scope",
        );
        let source = entry
            .get("source")
            .and_then(Value::as_object)
            .with_context(|| format!("entry {id} must carry a source object"))?;
        ensure!(
            source
                .get("file")
                .and_then(Value::as_str)
                .is_some_and(|f| !f.is_empty()),
            "entry {id} must record a non-empty source file",
        );
        for coordinate in ["line", "column"] {
            ensure!(
                source.get(coordinate).and_then(Value::as_u64).is_some(),
                "entry {id} must record a numeric source {coordinate}",
            );
        }
        ensure!(
            entry.get("embedded_default").is_some(),
            "entry {id} must serialise `embedded_default` even when null",
        );
    }
    Ok(())
}

/// Verifies command entries carry no field and argument entries carry three
/// distinct suffixes each.
fn assert_entry_ownership(entries: &[Value]) -> Result<()> {
    ensure_three_suffixes_per_field(&suffixes_by_field(entries)?)
}

/// Groups the entry kinds by the field that owns them.
///
/// An entry with no field must be a command entry, not an argument one.
fn suffixes_by_field(entries: &[Value]) -> Result<BTreeMap<String, BTreeSet<String>>> {
    let mut suffixes_per_field: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for entry in entries {
        let id = string_field(entry, "id", "<unknown>")?;
        let kind = string_field(entry, "kind", id)?;
        match entry.get("field").and_then(Value::as_str) {
            None => ensure!(
                !matches!(kind, "help" | "long_help" | "value_name"),
                "argument entry {id} must name its owning field",
            ),
            Some(field) => {
                suffixes_per_field
                    .entry(field.to_owned())
                    .or_default()
                    .insert(kind.to_owned());
            }
        }
    }
    Ok(suffixes_per_field)
}

/// Requires every field to expose exactly `help`, `long_help` and `value_name`.
fn ensure_three_suffixes_per_field(
    suffixes_per_field: &BTreeMap<String, BTreeSet<String>>,
) -> Result<()> {
    ensure!(
        !suffixes_per_field.is_empty(),
        "fixture must contribute at least one argument",
    );
    for (field, kinds) in suffixes_per_field {
        let expected = ["help", "long_help", "value_name"]
            .into_iter()
            .map(str::to_owned)
            .collect::<BTreeSet<_>>();
        ensure!(
            kinds == &expected,
            "field {field} must expose exactly help, long_help, and value_name; got {kinds:?}",
        );
    }
    Ok(())
}

/// Verifies schema output, warm-build preservation, and forced opt-in refresh.
#[test]
// Serial for the shared fixture crate's build tree, which each case cleans and rebuilds; not
// for the environment.
#[serial]
fn opt_in_artefact_is_schema_versioned_and_survives_a_warm_build() -> Result<()> {
    let cargo = fixture_cargo()?;
    // Keep the target's dependency cache warm between runs while ensuring a
    // previous opt-in build cannot make this first opt-out build pass by luck.
    clean_fixture(&cargo)?;
    let first_build = build_fixture(false, &cargo, None)?;
    ensure!(
        artefact_path(first_build.out_dir())?.is_none(),
        "build without opt-in must not emit an identifier artefact"
    );

    clean_fixture(&cargo)?;
    let opt_in_build = build_fixture(true, &cargo, None)?;
    let opt_in_out_dir = opt_in_build.out_dir().to_path_buf();
    let first = artefact(&opt_in_out_dir)?;
    let document: Value = serde_json::from_str(&first)?;
    ensure!(
        document.get("schema_version") == Some(&Value::from(1)),
        "expected schema version 1",
    );
    let entries = document
        .get("entries")
        .and_then(Value::as_array)
        .context("entries array")?;
    assert_entries_are_well_formed(entries)?;
    assert_entry_ownership(entries)?;

    let ids = entries
        .iter()
        .filter_map(|entry| entry.get("id").and_then(Value::as_str))
        .collect::<BTreeSet<_>>();
    for required in ["fixture-about", "simple-fixture-args-host-help"] {
        ensure!(
            ids.contains(required),
            "identifier artefact should contain {required}",
        );
    }
    // Guards the escaped regression where the arg id or the suffix was
    // re-spelled: `clap_derive` keeps the raw field name as the argument id,
    // and the long-help suffix is underscore-separated.
    ensure!(
        ids.contains("simple-fixture-args-is_dry_run-long_help"),
        "underscored fields must keep their raw field name and `long_help` suffix",
    );
    ensure!(
        !ids.iter().any(|id| id.contains("long-help")),
        "no identifier may use a hyphenated `long-help` suffix",
    );

    build_fixture(false, &cargo, Some(&opt_in_out_dir))?;
    ensure!(
        artefact(&opt_in_out_dir)? == first,
        "warm build without opt-in must not rewrite artefact"
    );

    clean_fixture(&cargo)?;
    ensure!(
        artefact_path(&opt_in_out_dir)?.is_none(),
        "clean must remove the previous opt-in artefact"
    );
    let rebuilt = build_fixture(true, &cargo, None)?;
    ensure!(
        artefact(rebuilt.out_dir())? == first,
        "forced opt-in rebuild must recreate the identifier artefact"
    );
    // The stable target exists to keep the dependency build warm; cleaning one
    // package must not quietly turn every phase back into a cold build of the
    // whole graph. Cargo reports fresh units in its JSON stream, so this is
    // observed rather than inferred from the clock.
    ensure!(
        rebuilt.counts().reused_dependencies(),
        "the forced rebuild should reuse the warm dependency build and recompile \
         only the fixture package: {}",
        rebuilt.counts().summary(),
    );
    Ok(())
}
