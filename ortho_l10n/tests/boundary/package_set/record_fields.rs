//! Refusal and invalidation cases for the preparation record.
//!
//! A record must be refused when one of its fields changes, when its packaging
//! recipe or verified invocation list no longer matches, or when a source-root
//! file such as the README is removed. Invalidating a record makes it read as
//! missing, while invalidating a target that does not exist yet is a no-op.
//! This module is included by `prepared_tests.rs` through a `#[path]`
//! attribute. It tests the `Record` type, the `invalidate` and `read_record`
//! helpers from `prepared.rs`, and that the persisted recipe names the flags
//! the package invocation passes. It uses the `Scene`, `TOOLCHAIN` and
//! `refusal` helpers defined in `prepared_tests.rs`, and the
//! `PACKAGING_INVOCATIONS` and `package_arguments` items from
//! `package_set/mod.rs`.

use super::super::super::{PACKAGING_INVOCATIONS, package_arguments};
use super::super::{RECORD_FILE, Record, invalidate, read_record};
use super::{Scene, TOOLCHAIN, refusal};
use anyhow::{Context, Result, ensure};
use camino::Utf8Path;
use cap_std::{ambient_authority, fs_utf8::Dir};
use rstest::rstest;

#[rstest]
#[case(|record: &mut Record| record.format = 0, "record format")]
#[case(|record: &mut Record| record.version.clear(), "version")]
#[case(|record: &mut Record| record.verified.clear(), "verified packaging invocation")]
#[case(|record: &mut Record| record.recipe.push_str(" --all-features"), "recipe changed")]
fn reject_mismatched_record(#[case] change: fn(&mut Record), #[case] reason: &str) -> Result<()> {
    let scene = Scene::new()?;
    scene.prepare()?;
    scene.check(TOOLCHAIN)?;
    let mut record: Record = serde_json::from_str(&read_record(&scene.target)?)?;
    change(&mut record);
    scene.put_in_target(Utf8Path::new(RECORD_FILE), &serde_json::to_vec(&record)?)?;
    let message = refusal(scene.check(TOOLCHAIN))?;
    ensure!(
        message.contains(reason) && message.contains("stale"),
        "unexpected refusal: {message}"
    );
    Ok(())
}

#[test]
fn removing_a_packaged_readme_invalidates_the_record() -> Result<()> {
    let scene = Scene::new()?;
    scene.put(Utf8Path::new("README.md"), b"packaged")?;
    scene.prepare()?;
    scene.check(TOOLCHAIN)?;
    Dir::open_ambient_dir(&scene.repository, ambient_authority())?.remove_file("README.md")?;
    let message = refusal(scene.check(TOOLCHAIN))?;
    ensure!(
        message.contains("changed README.md"),
        "unexpected refusal: {message}"
    );
    Ok(())
}
/// Preparation discards the old record before it replaces anything.
#[test]
fn invalidating_removes_the_record() -> Result<()> {
    let scene = Scene::new()?;
    scene.prepare()?;
    invalidate(&scene.target)?;
    let message = refusal(scene.check(TOOLCHAIN))?;
    ensure!(
        message.contains("no record"),
        "an invalidated record should read as missing: {message}",
    );
    Ok(())
}

/// Invalidating before any packaging has run is not an error.
#[test]
fn invalidating_a_target_that_does_not_exist_is_a_no_op() -> Result<()> {
    let scene = Scene::new()?;
    invalidate(&scene.repository.join("no-such-target"))
}

/// The recorded recipe names the flags the package invocation actually passes.
///
/// The persisted recipe is what a record-field mutation test edits. Without
/// this link, restoring an old recipe that omitted the shared package flags
/// would still let that test pass while the preparation no longer matched the
/// command it claims to have verified.
#[test]
fn the_recorded_recipe_names_the_flags_the_invocation_passes() -> Result<()> {
    let scene = Scene::new()?;
    scene.prepare()?;
    let record: Record = serde_json::from_str(&read_record(&scene.target)?)?;
    let recipe_flags_text = record
        .recipe
        .split(';')
        .find_map(|part| part.trim().strip_prefix("cargo package "))
        .context("the record recipe must name the cargo package invocation")?;
    let recipe_flags: Vec<&str> = recipe_flags_text.split_whitespace().collect();
    let mut invocation_flags: Option<Vec<String>> = None;
    for invocation in &PACKAGING_INVOCATIONS {
        let args = package_arguments(&scene.repository, invocation)?;
        let crate_list = invocation.crates.join(",");
        ensure!(
            record.recipe.contains(&format!("package [{crate_list}]")),
            "the record recipe must name the packaged crates {crate_list}: {}",
            record.recipe,
        );
        for (package, directory) in invocation.patched {
            ensure!(
                record.recipe.contains(&format!("{package}={directory}")),
                "the record recipe must name the patch {package}={directory}: {}",
                record.recipe,
            );
        }
        let flags: Vec<String> = args
            .iter()
            .skip(1)
            .filter(|argument| {
                argument.starts_with("--")
                    && argument.as_str() != "--manifest-path"
                    && argument.as_str() != "--config"
            })
            .cloned()
            .collect();
        if let Some(previous) = &invocation_flags {
            ensure!(
                previous == &flags,
                "the package invocations disagree on their flags: {previous:?} versus {flags:?}",
            );
        } else {
            invocation_flags = Some(flags);
        }
    }
    let expected_flags = invocation_flags.unwrap_or_default();
    let invocation_flag_refs: Vec<&str> = expected_flags.iter().map(String::as_str).collect();
    ensure!(
        recipe_flags == invocation_flag_refs,
        "the record recipe flags {recipe_flags:?} do not match the invocation flags \
         {invocation_flag_refs:?}",
    );
    Ok(())
}
