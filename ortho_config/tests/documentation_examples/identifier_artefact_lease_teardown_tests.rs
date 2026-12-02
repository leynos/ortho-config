//! A helper's teardown must stop its nested writer before the lease is freed.
//!
//! The lease inherited by a nested Cargo build keeps the target refused while
//! Cargo lives, but the build script that writes to the target does not hold
//! that handle. Killing the helper alone would therefore leave the build
//! writing after Cargo exits and the lease closes, and a replacement process
//! could acquire the target and clean it underneath the writer. These
//! regressions drive a real Cargo build and prove the shared supervisor-tree
//! teardown closes that window on both entry points:
//!
//! - [`tearing_down_a_wedged_helper_stops_the_writer_before_the_lease_is_reacquired`]
//!   forces a parent's `await_exit` bound to expire while a contender is
//!   blocked on the lease, then proves the contender acquires a quiet target.
//! - [`the_runner_deadline_kill_stops_the_writer_before_the_helper_reports`]
//!   proves the runner's own deadline kill still removes the whole build tree
//!   without waiting for the helper to die first.
//!
//! Each case is gated to platforms with confirmed tree ownership: Windows and
//! Unix targets that provide non-reaping root observation.

use super::identifier_artefact_lease_support::{
    ConfirmedTeardown, HELPER_DEADLINE, HELPER_STARTUP, Helper, announced_target, heartbeat_after,
    heartbeat_length, report_field, wait_for_heartbeat, wait_for_marker,
};
use anyhow::{Context, Result, ensure};
use cap_std::{ambient_authority, fs::Dir};
use serial_test::serial;
use std::time::Duration;
use tempfile::TempDir;

#[path = "identifier_artefact_lease_teardown_helpers.rs"]
mod helpers;

/// The qualified name of the ignored real-Cargo probe helper.
const NESTED_CARGO_HELPER: &str =
    "identifier_artefact_lease_cargo_build_tests::nested_cargo_helper";

/// The qualified name of the ignored contender helper.
const LEASE_CONTENDER: &str = "identifier_artefact_lease_teardown_tests::helpers::lease_contender";

/// The qualified name of the ignored deadline-probe helper.
const DEADLINE_PROBE_HELPER: &str =
    "identifier_artefact_lease_teardown_tests::helpers::deadline_probe_helper";

/// How long the parent watches the contender while the probe holds the lease.
const CONTENTION_WINDOW: Duration = Duration::from_millis(500);

/// How long the parent waits for a report from a helper it is driving.
///
/// The helper's own envelope is 600 s; the extra allowance covers the deadline
/// kill's cleanup, sampling, and the report.
const REPORT_WINDOW: Duration = Duration::from_secs(660);

/// The final name a helper publishes its report under.
const REPORT_FILE: &str = "report.txt";

/// The temporary name a report is written under before it is published.
const REPORT_PARTIAL: &str = "report.partial";

/// A parent's expired wait must stop the writer before the lease is reacquired.
#[test]
// Serial for the shared fixture crate's build tree and artefact lease, not for the environment.
#[serial]
fn tearing_down_a_wedged_helper_stops_the_writer_before_the_lease_is_reacquired() -> Result<()> {
    let scratch = TempDir::new().context("create the teardown scratch directory")?;
    let scratch_directory = Dir::open_ambient_dir(scratch.path(), ambient_authority())
        .context("open the teardown scratch directory")?;
    let mut probe = Helper::spawn_for(NESTED_CARGO_HELPER, scratch.path())?;
    wait_for_marker(&mut probe, &scratch_directory, "lease_held", HELPER_STARTUP)?;
    let target = announced_target(&scratch_directory)?;
    let target_directory =
        Dir::open_ambient_dir(&target, ambient_authority()).context("open the leased target")?;
    wait_for_heartbeat(&mut probe, &target_directory, 2, HELPER_STARTUP)?;

    let mut contender = Helper::spawn_for(LEASE_CONTENDER, scratch.path())?;
    wait_for_marker(
        &mut contender,
        &scratch_directory,
        "waiting",
        HELPER_STARTUP,
    )?;
    // The probe still holds the lease, so the contender cannot have acquired
    // it, and the writer is still able to write.
    std::thread::sleep(CONTENTION_WINDOW);
    ensure!(
        !scratch_directory.exists("acquired"),
        "the contender acquired the target while the probe still held its lease",
    );
    let before = heartbeat_length(&target_directory)?;
    ensure!(
        heartbeat_after(&target_directory, CONTENTION_WINDOW)? > before,
        "the probe's writer should still be writing while the probe holds the lease",
    );

    // A zero bound forces the timeout path, which runs the supervisor-tree
    // teardown before returning.
    let error = probe
        .await_exit(Duration::ZERO)
        .err()
        .context("a zero-limit wait should report a timeout")?;
    let teardown = error
        .downcast_ref::<ConfirmedTeardown>()
        .context("the timeout should carry a confirmed teardown report")?;
    #[cfg(unix)]
    ensure!(
        teardown.0.survivors().is_empty(),
        "a confirmed teardown reports no survivors: {}",
        teardown.0,
    );
    #[cfg(unix)]
    ensure!(
        teardown.0.signalled_groups().len() >= 2,
        "teardown signals the nested Cargo group and the probe group: {}",
        teardown.0,
    );
    #[cfg(windows)]
    ensure!(
        teardown.0.active_processes() == 0,
        "the outer job should have no active processes after teardown: {}",
        teardown.0,
    );

    // The target becomes acquirable only after the inherited lease closes.
    wait_for_marker(
        &mut contender,
        &scratch_directory,
        REPORT_FILE,
        REPORT_WINDOW,
    )?;
    let report = scratch_directory
        .read_to_string(REPORT_FILE)
        .context("read the contender's report")?;
    let lease_wait_ms = report_field(&report, "lease_wait_ms")?
        .parse::<u128>()
        .context("parse the contender's lease wait")?;
    ensure!(
        lease_wait_ms >= CONTENTION_WINDOW.as_millis(),
        "the contender waited only {lease_wait_ms} ms for the lease, so it did not \
         contend with the probe",
    );
    ensure!(
        report_field(&report, "writer_alive_before_wait")? == "true",
        "the writer should have been alive while the contender began waiting:\n{report}",
    );
    let before_wait_heartbeat = report_field(&report, "heartbeat_before_wait")?
        .parse::<u64>()
        .context("parse the contender's pre-wait heartbeat sample")?;
    ensure!(
        report_field(&report, "writer_alive_at_acquire")? == "false",
        "the contender found the writer still alive at acquisition:\n{report}",
    );
    let acquired_heartbeat = report_field(&report, "heartbeat_at_acquire")?
        .parse::<u64>()
        .context("parse the contender's first heartbeat sample")?;
    let settled_heartbeat = report_field(&report, "heartbeat_after_window")?
        .parse::<u64>()
        .context("parse the contender's second heartbeat sample")?;
    ensure!(
        acquired_heartbeat >= before_wait_heartbeat,
        "the heartbeat went backwards across the acquisition: {before_wait_heartbeat} \
         before the wait, {acquired_heartbeat} after",
    );
    ensure!(
        acquired_heartbeat == settled_heartbeat,
        concat!(
            "the heartbeat kept growing after the lease was reacquired: ",
            "{} then {}",
        ),
        acquired_heartbeat,
        settled_heartbeat,
    );

    scratch_directory
        .write("ack", b"ack")
        .context("acknowledge the contender's report")?;
    let status = contender
        .await_exit(HELPER_DEADLINE)
        .context("the contender did not exit after its report was acknowledged")?;
    ensure!(
        status.success(),
        "the contender failed with {status:?}; its scratch directory is {}",
        scratch.path().display(),
    );
    Ok(())
}

/// The runner's deadline kill must remove the build tree before it reports.
#[test]
// Serial for the shared fixture crate's build tree and artefact lease, not for the environment.
#[serial]
fn the_runner_deadline_kill_stops_the_writer_before_the_helper_reports() -> Result<()> {
    let scratch = TempDir::new().context("create the deadline scratch directory")?;
    let scratch_directory = Dir::open_ambient_dir(scratch.path(), ambient_authority())
        .context("open the deadline scratch directory")?;
    let mut helper = Helper::spawn_for(DEADLINE_PROBE_HELPER, scratch.path())?;
    // The helper waits for our acknowledgement after writing the report, so
    // the marker also proves the helper was still running when it appeared.
    wait_for_marker(&mut helper, &scratch_directory, REPORT_FILE, REPORT_WINDOW)?;
    ensure!(
        helper.try_status()?.is_none(),
        "the helper should still be running when its report appears",
    );
    let report = scratch_directory
        .read_to_string(REPORT_FILE)
        .context("read the deadline helper's report")?;
    ensure!(
        report_field(&report, "writer_alive")? == "false",
        "the runner's deadline kill left the writer alive:\n{report}",
    );
    let heartbeat_before = report_field(&report, "heartbeat_before")?
        .parse::<u64>()
        .context("parse the helper's first heartbeat sample")?;
    let heartbeat_after_sample = report_field(&report, "heartbeat_after")?
        .parse::<u64>()
        .context("parse the helper's second heartbeat sample")?;
    ensure!(
        heartbeat_before == heartbeat_after_sample,
        concat!(
            "the heartbeat kept growing after the runner's deadline kill: ",
            "{} then {}",
        ),
        heartbeat_before,
        heartbeat_after_sample,
    );

    scratch_directory
        .write("ack", b"ack")
        .context("acknowledge the deadline helper's report")?;
    let status = helper
        .await_exit(HELPER_DEADLINE)
        .context("the deadline helper did not exit after its report was acknowledged")?;
    ensure!(
        status.success(),
        "the deadline helper failed with {status:?}; its scratch directory is {}",
        scratch.path().display(),
    );
    Ok(())
}
