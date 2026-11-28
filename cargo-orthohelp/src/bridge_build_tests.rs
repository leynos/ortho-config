//! Behavioural coverage for private bridge build ownership.

#[path = "bridge_build_test_support.rs"]
mod support;

use anyhow::{Result, ensure};
use cap_std::ambient_authority;
use cap_std::fs_utf8::{Dir, OpenOptions};
use rstest::rstest;
use std::cell::Cell;
use std::io::Write;
use std::thread;
use std::time::Duration;
use tempfile::tempdir;

use super::MARKER_FILE;

#[test]
fn workspace_binary_cannot_replace_generated_bridge_snapshot() -> Result<()> {
    let temporary = tempdir()?;
    let target = support::utf8_path(temporary.path().join("target"))?;
    let snapshot = support::utf8_path(temporary.path().join("private-run"))?;
    let binary_name = super::super::workspace::bridge_binary_target_name(
        camino::Utf8Path::new("/workspace/fixture"),
        &snapshot,
    );

    let executable = support::build_probe("overlap", &target, &snapshot, &binary_name)?;
    let content = support::read_text(&executable)?;
    let ordinary_binary = target
        .join("wasm32-unknown-unknown/release")
        .join(support::binary_file_name("orthohelp_bridge"));

    ensure!(binary_name != "orthohelp_bridge");
    ensure!(executable == snapshot.join(support::binary_file_name(&binary_name)));
    ensure!(content == "bridge fixture");
    ensure!(support::read_text(&ordinary_binary)? == "ordinary workspace binary");
    #[cfg(unix)]
    support::ensure_executable(&executable)?;
    ensure!(!support::path_exists(&target.join(MARKER_FILE))?);
    ensure!(!support::path_exists(
        &target
            .join("wasm32-unknown-unknown/release")
            .join(support::binary_file_name(&binary_name))
    )?);
    ensure!(!support::path_exists(
        &target
            .join("wasm32-unknown-unknown/release")
            .join(format!("{binary_name}.d"))
    )?);
    ensure!(!support::path_exists(
        &target
            .join("wasm32-unknown-unknown/release/deps")
            .join(format!("{binary_name}-fixture-hash"))
    )?);
    Ok(())
}

#[test]
fn output_cleanup_failure_does_not_discard_private_snapshot() -> Result<()> {
    let temporary = tempdir()?;
    let target = support::utf8_path(temporary.path().join("target"))?;
    let snapshot = support::utf8_path(temporary.path().join("private-run"))?;
    let executable = support::build_probe(
        "cleanup-failure",
        &target,
        &snapshot,
        "orthohelp_bridge_fixture",
    )?;

    ensure!(support::read_text(&executable)? == "bridge fixture");
    ensure!(!support::path_exists(
        &target
            .join("wasm32-unknown-unknown/release")
            .join(support::binary_file_name("orthohelp_bridge_fixture"))
    )?);
    ensure!(support::path_exists(
        &target
            .join("wasm32-unknown-unknown/release/deps")
            .join("orthohelp_bridge_fixture-fixture-hash")
    )?);
    Ok(())
}

#[rstest]
#[case("malformed", "invalid Cargo JSON record")]
#[case("oversized", "exceeded 128 KiB")]
fn invalid_records_fail_and_clear_marker(#[case] mode: &str, #[case] expected: &str) -> Result<()> {
    let temporary = tempdir()?;
    let target = support::utf8_path(temporary.path().join("target"))?;
    let snapshot = support::utf8_path(temporary.path().join("private-run"))?;
    support::create_directory_all(&snapshot)?;
    let result = support::build_probe(mode, &target, &snapshot, "orthohelp_bridge_fixture");

    let error = result
        .err()
        .ok_or_else(|| anyhow::anyhow!("invalid Cargo stream succeeded"))?;
    ensure!(error.to_string().contains(expected));
    ensure!(!support::path_exists(&target.join(MARKER_FILE))?);
    Ok(())
}

/// Lay down the marker an owner killed mid-build leaves behind.
fn leave_dead_owner_marker(target: &camino::Utf8Path) -> Result<()> {
    support::create_directory_all(target)?;
    let target_dir = Dir::open_ambient_dir(target, ambient_authority())?;
    target_dir
        .open_with(MARKER_FILE, OpenOptions::new().write(true).create_new(true))?
        .write_all(b"interrupted owner")?;
    Ok(())
}

/// Run a build whose runner fails, and report whether the runner was reached.
fn build_reaching_runner(
    target: &camino::Utf8Path,
    snapshot: &camino::Utf8Path,
) -> Result<(bool, String)> {
    support::create_directory_all(snapshot)?;
    let runner_called = Cell::new(false);
    let result =
        super::build_and_snapshot_with(target, snapshot, "orthohelp_bridge_fixture", || {
            runner_called.set(true);
            Err(super::CargoFailure::confirmed(
                crate::error::OrthohelpError::Message("runner reached".to_owned()),
            ))
        });
    let error = result
        .err()
        .ok_or_else(|| anyhow::anyhow!("the build unexpectedly succeeded"))?;
    Ok((runner_called.get(), error.to_string()))
}

/// The lock owner is dead (the caller holds the build lock) and no Cargo holds
/// its own build lock, so the marker is reclaimed and the build proceeds.
#[test]
fn dead_owner_marker_is_reclaimed_when_no_cargo_lock_is_held() -> Result<()> {
    let temporary = tempdir()?;
    let target = support::utf8_path(temporary.path().join("target"))?;
    let snapshot = support::utf8_path(temporary.path().join("private-run"))?;
    leave_dead_owner_marker(&target)?;

    let (runner_reached, message) = build_reaching_runner(&target, &snapshot)?;

    ensure!(
        runner_reached,
        "the build should proceed past a reclaimed marker: {message}"
    );
    ensure!(
        message.contains("runner reached"),
        "unexpected error: {message}"
    );
    ensure!(
        !support::path_exists(&target.join(MARKER_FILE))?,
        "the reclaimed marker should be gone after the build settles"
    );
    Ok(())
}

/// A Cargo that outlived its owner still holds its build lock, so the marker
/// stays and the refusal names the lock.
#[test]
fn marker_is_kept_while_a_cargo_build_lock_is_held() -> Result<()> {
    use fs4::FileExt;
    let temporary = tempdir()?;
    let target = support::utf8_path(temporary.path().join("target"))?;
    let snapshot = support::utf8_path(temporary.path().join("private-run"))?;
    leave_dead_owner_marker(&target)?;
    let profile = target.join("wasm32-unknown-unknown/release");
    support::create_directory_all(&profile)?;
    let held = Dir::open_ambient_dir(&profile, ambient_authority())?
        .open_with(
            ".cargo-lock",
            OpenOptions::new().read(true).write(true).create(true),
        )?
        .into_std();
    FileExt::lock(&held)?;

    let (runner_reached, message) = build_reaching_runner(&target, &snapshot)?;

    ensure!(
        !runner_reached,
        "the runner must not start beside a live Cargo"
    );
    ensure!(
        message.contains("wasm32-unknown-unknown/release/.cargo-lock"),
        "the refusal should name the held lock: {message}"
    );
    ensure!(
        support::path_exists(&target.join(MARKER_FILE))?,
        "the marker must stay while a writer may live"
    );
    drop(held);
    Ok(())
}

#[test]
fn separate_processes_snapshot_same_named_artifacts_privately() -> Result<()> {
    let temporary = tempdir()?;
    let root = support::utf8_path(temporary.path().to_path_buf())?;
    let target = root.join("target");
    let coordination = root.join("coordination");
    let snapshot_a = root.join("snapshot-a");
    let snapshot_b = root.join("snapshot-b");
    for path in [&target, &coordination, &snapshot_a, &snapshot_b] {
        support::create_directory_all(path)?;
    }
    let mut first = support::owner_process("A", &target, &coordination, &snapshot_a)?;
    let mut first_child = support::ProbeProcess::spawn(&mut first)?;
    let release_first_owner = support::release_owner_on_drop(&coordination);
    support::wait_for_probe_file(&mut first_child, &coordination.join("started-A"))?;

    let mut second = support::owner_process("B", &target, &coordination, &snapshot_b)?;
    let mut second_child = support::ProbeProcess::spawn(&mut second)?;
    support::wait_for_probe_file(&mut second_child, &coordination.join("attempted-B"))?;
    thread::sleep(Duration::from_millis(250));
    let started_while_locked = support::path_exists(&coordination.join("started-B"))?;
    support::write_bytes(&coordination.join("release-A"), b"release")?;
    drop(release_first_owner);

    let first_result = first_child.wait();
    let second_result = second_child.wait();
    first_result?;
    second_result?;
    ensure!(
        !started_while_locked,
        "second build started while the lock was held"
    );
    ensure!(
        support::read_text(
            &snapshot_a.join(support::binary_file_name("orthohelp_bridge_fixture"))
        )? == "A"
    );
    ensure!(
        support::read_text(
            &snapshot_b.join(support::binary_file_name("orthohelp_bridge_fixture"))
        )? == "B"
    );
    Ok(())
}

#[test]
#[ignore = "invoked as a separate lock owner by bridge-build tests"]
fn cross_process_owner_probe() -> Result<()> {
    support::run_owner_process()
}
