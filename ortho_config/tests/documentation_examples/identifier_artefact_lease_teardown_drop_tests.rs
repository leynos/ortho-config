//! Drop-path regressions for the lease fixture.
//!
//! These scenarios lease a target private to themselves, spawn a helper that
//! holds the lease through its inherited standard input, and prove that
//! dropping the fixture stops the helper and its nested writer before the
//! lease becomes available to a contender.

use super::super::REPORT_FILE;
use super::ProbeFixture;
use super::tests::assert_target_acquirable;
use crate::identifier_artefact_e2e_support::lease;
use crate::identifier_artefact_lease_support::{
    HELPER_DEADLINE, HELPER_STARTUP, Helper, TEARDOWN, heartbeat_after, heartbeat_length,
    report_field, wait_for_marker,
};
use crate::process_liveness::process_is_active;
use crate::scenario;
use anyhow::{Context, Result, ensure};
use cap_std::{ambient_authority, fs::Dir};
use serial_test::serial;
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// The qualified name of the passive helper.
const PASSIVE_HELPER: &str =
    "identifier_artefact_lease_teardown_tests::child_tests::passive_helper";

/// The qualified name of the nested writer drop helper.
const NESTED_WRITER_HELPER: &str =
    "identifier_artefact_lease_teardown_tests::child_tests::nested_writer_helper";

/// The qualified name of the private-target lease contender helper.
const PRIVATE_LEASE_CONTENDER: &str =
    "identifier_artefact_lease_teardown_tests::helpers::private_lease_contender";

/// Start a passive helper on a target private to this regression.
///
/// The drop path needs a live helper that holds a lease, not the shared
/// fixture target. A private target keeps this scenario from competing
/// with the real-Cargo regressions for the one shared lease, which would
/// otherwise starve whichever helper acquired it second.
pub(super) fn start_passive_fixture(scratch: &TempDir, deadline: Instant) -> Result<ProbeFixture> {
    let scratch_directory = Dir::open_ambient_dir(scratch.path(), ambient_authority())
        .context("open the drop scratch directory")?;
    let target = scratch.path().join("drop-target");
    let lease = lease::acquire(&target, deadline).context("lease the private drop target")?;
    // The helper inherits the lease handle on stdin, so it holds the
    // private target for as long as it lives. The fixture keeps the
    // original handle, so the drop path must stop the helper before that
    // handle is released.
    let probe = Helper::spawn_for_with_stdin(
        PASSIVE_HELPER,
        scratch.path(),
        Some(lease.inherited_handle()?),
    )?;
    let target_directory =
        Dir::open_ambient_dir(&target, ambient_authority()).context("open the drop target")?;
    Ok(ProbeFixture {
        probe: Some(probe),
        scratch: scratch_directory,
        target_directory: Some(target_directory),
        held_lease: None,
        private_lease: Some(lease),
        private_target: Some(target),
    })
}

#[test]
#[serial]
fn dropping_a_live_fixture_stops_the_helper_and_releases_the_parent_lease() -> Result<()> {
    let scratch = TempDir::new().context("create the drop scratch directory")?;
    let scratch_directory = Dir::open_ambient_dir(scratch.path(), ambient_authority())
        .context("open the drop scratch directory")?;
    let deadline = scenario::deadline();
    let mut fixture = start_passive_fixture(&scratch, deadline)?;
    let target = fixture
        .private_target
        .clone()
        .context("the drop fixture should lease a private target")?;
    scratch_directory
        .write("target.txt", target.display().to_string())
        .context("announce the drop fixture target")?;
    let root = fixture.probe_mut()?.pid()?;
    scratch_directory
        .write("writer_pid", root.to_string())
        .context("announce the passive helper's PID")?;
    let mut contender = Helper::spawn_for(PRIVATE_LEASE_CONTENDER, scratch.path())?;
    wait_for_marker(
        &mut contender,
        &scratch_directory,
        "waiting",
        HELPER_STARTUP,
    )?;
    drop(fixture);
    // A helper this process started is terminated by its own supervisor
    // before the substituted reaper returns, so the root must already be
    // gone; the bounded wait only absorbs the kernel's reaping latency.
    let settled = Instant::now() + TEARDOWN;
    while process_is_active(root)? {
        ensure!(
            Instant::now() < settled,
            "the helper was still active after its drop-time teardown",
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    wait_for_marker(
        &mut contender,
        &scratch_directory,
        REPORT_FILE,
        HELPER_STARTUP,
    )?;
    let report = scratch_directory
        .read_to_string(REPORT_FILE)
        .context("read the private contender's report")?;
    ensure!(
        report_field(&report, "writer_alive_at_acquire")? == "false",
        "the writer was still active when the contender acquired the released lease:\n{report}",
    );
    scratch_directory
        .write("ack", b"ack")
        .context("acknowledge the private contender's report")?;
    let status = contender
        .expire_and_teardown(HELPER_DEADLINE)
        .context("the private contender did not exit after its report was acknowledged")?;
    ensure!(
        status.success(),
        "the private contender failed with {status:?}",
    );
    assert_target_acquirable(&target)
}

/// Set up a nested-writer fixture with its contended lease and announce the target.
fn start_nested_drop_fixture(
    scratch: &TempDir,
    deadline: Instant,
) -> Result<(ProbeFixture, Dir, std::path::PathBuf)> {
    let scratch_directory = Dir::open_ambient_dir(scratch.path(), ambient_authority())
        .context("open the nested drop scratch directory")?;
    let target = scratch.path().join("nested-drop-target");
    let lease = lease::acquire(&target, deadline).context("lease the private nested target")?;
    let helper_probe = Helper::spawn_for_with_stdin(
        NESTED_WRITER_HELPER,
        scratch.path(),
        Some(lease.inherited_handle()?),
    )?;
    let target_handle =
        Dir::open_ambient_dir(&target, ambient_authority()).context("open the nested target")?;
    scratch_directory
        .write("target.txt", target.display().to_string())
        .context("announce the nested drop target")?;
    let reports_directory = scratch_directory
        .try_clone()
        .context("clone the scratch handle")?;
    let fixture = ProbeFixture {
        probe: Some(helper_probe),
        scratch: scratch_directory,
        target_directory: Some(target_handle),
        held_lease: None,
        private_lease: Some(lease),
        private_target: Some(target.clone()),
    };
    Ok((fixture, reports_directory, target))
}

/// Wait until `writer` is inactive after the drop-time teardown.
fn wait_until_inactive_after_drop(writer: u32, label: &str) -> Result<()> {
    let settled = Instant::now() + TEARDOWN;
    while process_is_active(writer)? {
        ensure!(
            Instant::now() < settled,
            "the {label} was still active after its drop-time teardown",
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// Wait for the private contender's report, assert the writer was inactive,
/// acknowledge it, and wait for the contender to exit successfully.
fn finish_private_contender(
    contender: &mut Helper,
    reports: &Dir,
    writer_label: &str,
) -> Result<()> {
    wait_for_marker(contender, reports, REPORT_FILE, HELPER_STARTUP)?;
    let report = reports
        .read_to_string(REPORT_FILE)
        .context("read the private contender's report")?;
    ensure!(
        report_field(&report, "writer_alive_at_acquire")? == "false",
        "the {writer_label} was still active when the contender acquired the released lease:\n{report}",
    );
    reports
        .write("ack", b"ack")
        .context("acknowledge the private contender's report")?;
    let status = contender
        .expire_and_teardown(HELPER_DEADLINE)
        .context("the private contender did not exit after its report was acknowledged")?;
    ensure!(
        status.success(),
        "the private contender failed with {status:?}",
    );
    Ok(())
}

/// The drop path stops a nested writer before releasing the helper's lease.
///
/// The helper adopts the private target's lease and starts a nested writer
/// with no inherited handle, so the writer can still write while the helper
/// alone holds the lease. A contender waits on that lease before `drop`; its
/// report samples the writer's liveness at the moment the lease was released.
/// Only a teardown that kills the nested writer before closing the helper's
/// inherited handle reaches `writer_alive_at_acquire == false`, and the
/// heartbeat must stop growing as well.
#[test]
#[serial]
fn dropping_a_live_fixture_stops_the_nested_writer_before_releasing_the_lease() -> Result<()> {
    let scratch = TempDir::new().context("create the nested drop scratch directory")?;
    let deadline = scenario::deadline();
    let (mut fixture, reports_directory, target) = start_nested_drop_fixture(&scratch, deadline)?;
    let probe_handle = fixture
        .probe
        .as_mut()
        .context("the probe fixture was already finished")?;
    wait_for_marker(probe_handle, &fixture.scratch, "writer_pid", HELPER_STARTUP)?;
    wait_until_heartbeat_started(&fixture)?;
    let writer = read_writer_pid(&fixture.scratch)?;
    let mut contender = Helper::spawn_for(PRIVATE_LEASE_CONTENDER, scratch.path())?;
    wait_for_marker(&mut contender, &fixture.scratch, "waiting", HELPER_STARTUP)?;
    drop(fixture);
    wait_until_inactive_after_drop(writer, "nested writer")?;
    finish_private_contender(&mut contender, &reports_directory, "nested writer")?;
    let reopened_target =
        Dir::open_ambient_dir(&target, ambient_authority()).context("reopen the nested target")?;
    let settled_heartbeat = heartbeat_length(&reopened_target)?;
    ensure!(
        heartbeat_after(&reopened_target, Duration::from_millis(400))? == settled_heartbeat,
        "the heartbeat kept growing after the nested writer's drop-time teardown",
    );
    Ok(())
}

/// Wait until the nested writer has produced a heartbeat byte.
fn wait_until_heartbeat_started(fixture: &ProbeFixture) -> Result<()> {
    let deadline = Instant::now() + HELPER_STARTUP;
    while heartbeat_length(fixture.target()?)? == 0 {
        ensure!(
            Instant::now() < deadline,
            "timed out waiting for the nested writer's heartbeat",
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// Read the nested writer's PID from the scratch directory.
fn read_writer_pid(scratch: &Dir) -> Result<u32> {
    scratch
        .read_to_string("writer_pid")
        .context("read the nested writer's PID")?
        .trim()
        .parse()
        .context("parse the nested writer's PID")
}
