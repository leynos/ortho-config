//! Refusal and invalidation cases for the preparation record.
//!
//! A record must be refused when one of its fields changes, when a packaged
//! file is removed, or when it is invalidated, even if the sources and
//! archives still match. This module is included by `prepared_tests.rs`
//! through a `#[path]` attribute. It tests the `Record` type and the
//! `invalidate` and `read_record` helpers from `prepared.rs`, and it uses the
//! `Scene`, `TOOLCHAIN` and `refusal` helpers from `package_set/mod.rs`.

use super::super::{RECORD_FILE, Record, invalidate, read_record};
use super::{Scene, TOOLCHAIN, refusal};
use anyhow::{Result, ensure};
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
