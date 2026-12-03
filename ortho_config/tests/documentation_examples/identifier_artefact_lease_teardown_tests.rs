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

use super::identifier_artefact_e2e_support::{FixtureCargo, locate_fixture};
use super::identifier_artefact_lease_support::{
    ConfirmedTeardown, HELPER_DEADLINE, HELPER_STARTUP, Helper, announced_target, heartbeat_after,
    heartbeat_length, report_field, wait_for_heartbeat, wait_for_marker,
};
use super::scenario;
use crate::process_liveness::process_is_active;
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

/// The probe and the handles its parent observes it through.
struct ProbeFixture {
    /// The probe process and its supervised tree.
    probe: Helper,
    /// The scratch directory shared with the probe.
    scratch: Dir,
    /// A capability handle on the leased target, opened during startup.
    target_directory: Option<Dir>,
    /// The lease the parent holds until teardown is confirmed.
    ///
    /// Declared after `probe` so the probe's drop-time teardown runs before
    /// the lease is released.
    held_lease: Option<FixtureCargo>,
}

impl ProbeFixture {
    /// Release the parent's lease after a confirmed teardown.
    fn release_lease(&mut self) {
        drop(self.held_lease.take());
    }

    /// The opened target directory, once startup has reached it.
    fn target(&self) -> Result<&Dir> {
        self.target_directory
            .as_ref()
            .context("the probe target was not opened during startup")
    }
}

impl Drop for ProbeFixture {
    fn drop(&mut self) {
        // Run the probe's teardown before deciding whether the independent
        // parent lease may be released. An unconfirmed teardown keeps the
        // lease held until the process exits.
        self.probe.ensure_teardown();
        if self.probe.teardown_failed()
            && let Some(lease) = self.held_lease.take()
        {
            std::mem::forget(lease);
        }
    }
}

/// Start the probe and wait until its nested writer is producing heartbeats.
fn start_probe(scratch: &TempDir) -> Result<ProbeFixture> {
    let scratch_directory = Dir::open_ambient_dir(scratch.path(), ambient_authority())
        .context("open the teardown scratch directory")?;
    let deadline = scenario::deadline();
    let held_lease = locate_fixture(deadline)?
        .lease(deadline, None)
        .context("lease the target for the probe")?;
    let probe = Helper::spawn_adopting(NESTED_CARGO_HELPER, scratch.path(), &held_lease)?;
    // Construct the guard before any startup step that can fail, so a failed
    // wait still runs teardown and retains the parent lease if it is
    // unconfirmed.
    let mut fixture = ProbeFixture {
        probe,
        scratch: scratch_directory,
        target_directory: None,
        held_lease: Some(held_lease),
    };
    wait_for_marker(
        &mut fixture.probe,
        &fixture.scratch,
        "lease_held",
        HELPER_STARTUP,
    )?;
    let target = announced_target(&fixture.scratch)?;
    let target_directory =
        Dir::open_ambient_dir(&target, ambient_authority()).context("open the leased target")?;
    wait_for_heartbeat(&mut fixture.probe, &target_directory, 2, HELPER_STARTUP)?;
    fixture.target_directory = Some(target_directory);
    Ok(fixture)
}

/// Start the contender and wait until it reports that it is contending.
fn start_contender(scratch: &TempDir, fixture: &ProbeFixture) -> Result<Helper> {
    let mut contender = Helper::spawn_for(LEASE_CONTENDER, scratch.path())?;
    wait_for_marker(&mut contender, &fixture.scratch, "waiting", HELPER_STARTUP)?;
    Ok(contender)
}

/// Assert the probe holds the lease and its writer is still writing.
fn assert_contention(fixture: &ProbeFixture) -> Result<()> {
    std::thread::sleep(CONTENTION_WINDOW);
    ensure!(
        !fixture.scratch.exists("acquired"),
        "the contender acquired the target while the probe still held its lease",
    );
    let before = heartbeat_length(fixture.target()?)?;
    ensure!(
        heartbeat_after(fixture.target()?, CONTENTION_WINDOW)? > before,
        "the probe's writer should still be writing while the probe holds the lease",
    );
    Ok(())
}

/// Assert the timeout carries a confirmed supervisor-tree teardown.
fn assert_teardown_confirmed(error: &anyhow::Error) -> Result<()> {
    let teardown = error
        .downcast_ref::<ConfirmedTeardown>()
        .context("the timeout should carry a confirmed teardown report")?;
    #[cfg(unix)]
    {
        ensure!(
            teardown.0.survivors().is_empty(),
            "a confirmed teardown reports no survivors: {}",
            teardown.0,
        );
        ensure!(
            teardown.0.signalled_groups().len() >= 2,
            "teardown signals the nested Cargo group and the probe group: {}",
            teardown.0,
        );
    }
    #[cfg(windows)]
    ensure!(
        teardown.0.active_processes() == 0,
        "the outer job should have no active processes after teardown: {}",
        teardown.0,
    );
    Ok(())
}

/// Assert the contender observed the writer alive, then stopped at acquisition.
fn assert_contender_report(report: &str) -> Result<()> {
    let lease_wait_ms = report_field(report, "lease_wait_ms")?
        .parse::<u128>()
        .context("parse the contender's lease wait")?;
    ensure!(
        lease_wait_ms >= CONTENTION_WINDOW.as_millis(),
        concat!(
            "the contender waited only {} ms for the lease, ",
            "so it did not contend with the probe",
        ),
        lease_wait_ms,
    );
    ensure!(
        report_field(report, "writer_alive_before_wait")? == "true",
        "the writer should have been alive while the contender began waiting:\n{report}",
    );
    let before_wait_heartbeat = report_field(report, "heartbeat_before_wait")?
        .parse::<u64>()
        .context("parse the contender's pre-wait heartbeat sample")?;
    let before_acquire_heartbeat = report_field(report, "heartbeat_before_acquire")?
        .parse::<u64>()
        .context("parse the contender's pre-acquisition heartbeat sample")?;
    let writer_alive_before_acquire = report_field(report, "writer_alive_before_acquire")?;
    ensure!(
        report_field(report, "writer_alive_at_acquire")? == "false",
        "the contender found the writer still alive at acquisition:\n{report}",
    );
    let acquired_heartbeat = report_field(report, "heartbeat_at_acquire")?
        .parse::<u64>()
        .context("parse the contender's first heartbeat sample")?;
    // A writer that was already gone cannot grow the heartbeat. One that was
    // still alive just before the attempt may finish its last write and exit
    // before the lease is released; the acquisition-time liveness and the
    // post-acquisition stability checks cover that case without rejecting a
    // correct hand-off.
    if writer_alive_before_acquire == "false" {
        ensure!(
            before_acquire_heartbeat == acquired_heartbeat,
            concat!(
                "the heartbeat grew while the writer was already gone: ",
                "{} before the successful attempt, {} after",
            ),
            before_acquire_heartbeat,
            acquired_heartbeat,
        );
    }
    let settled_heartbeat = report_field(report, "heartbeat_after_window")?
        .parse::<u64>()
        .context("parse the contender's second heartbeat sample")?;
    ensure!(
        acquired_heartbeat >= before_wait_heartbeat,
        concat!(
            "the heartbeat went backwards across the acquisition: ",
            "{} before the wait, {} after",
        ),
        before_wait_heartbeat,
        acquired_heartbeat,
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
    Ok(())
}

/// A controlled report keeps a writer alive across the acquisition.
fn live_writer_report() -> String {
    concat!(
        "lease_wait_ms=600\n",
        "writer_alive_before_wait=true\n",
        "heartbeat_before_wait=10\n",
        "writer_alive_before_acquire=true\n",
        "heartbeat_before_acquire=11\n",
        "writer_alive_at_acquire=true\n",
        "heartbeat_at_acquire=12\n",
        "heartbeat_after_window=13\n",
    )
    .to_owned()
}

/// The checker rejects a writer that is still alive at acquisition.
#[test]
fn the_handoff_checker_rejects_a_live_writer_at_acquisition() {
    let error = assert_contender_report(&live_writer_report())
        .expect_err("a writer alive at acquisition must fail the hand-off check");
    assert!(
        error.to_string().contains("still alive at acquisition"),
        "the failure names the acquisition-time liveness: {error:#}",
    );
}

/// The checker accepts a writer that wrote before acquisition and then died.
#[test]
fn the_handoff_checker_accepts_a_writer_that_stopped_before_acquisition() {
    let report = concat!(
        "lease_wait_ms=600\n",
        "writer_alive_before_wait=true\n",
        "heartbeat_before_wait=10\n",
        "writer_alive_before_acquire=true\n",
        "heartbeat_before_acquire=11\n",
        "writer_alive_at_acquire=false\n",
        "heartbeat_at_acquire=12\n",
        "heartbeat_after_window=12\n",
    );
    assert_contender_report(report)
        .expect("a writer that stopped before acquisition is a valid hand-off");
}

/// A parent's expired wait must stop the writer before the lease is reacquired.
#[test]
// Serial for the shared fixture crate's build tree and artefact lease, not for the environment.
#[serial]
fn tearing_down_a_wedged_helper_stops_the_writer_before_the_lease_is_reacquired() -> Result<()> {
    let scratch = TempDir::new().context("create the teardown scratch directory")?;
    let mut fixture = start_probe(&scratch)?;
    let mut contender = start_contender(&scratch, &fixture)?;
    assert_contention(&fixture)?;

    // A zero bound forces the timeout path, which runs the supervisor-tree
    // teardown before returning.
    let error = fixture
        .probe
        .await_exit(Duration::ZERO)
        .err()
        .context("a zero-limit wait should report a timeout")?;
    assert_teardown_confirmed(&error)?;
    // The writer must already be gone before the parent gives up its own
    // handle; this ordering is independent of the contender's sampling.
    let writer_pid = helpers::read_writer_pid(&fixture.scratch)?;
    ensure!(
        !process_is_active(writer_pid)?,
        "the probe's writer was still active when the parent released the lease",
    );
    let heartbeat_before_release = heartbeat_length(fixture.target()?)?;
    ensure!(
        heartbeat_after(fixture.target()?, CONTENTION_WINDOW)? == heartbeat_before_release,
        "the heartbeat changed before the parent released the lease",
    );
    // The parent's handle is the independent exclusion gate: the contender
    // can acquire only after the confirmed teardown and this release.
    fixture.release_lease();

    // The target becomes acquirable only after the inherited lease closes.
    wait_for_marker(&mut contender, &fixture.scratch, REPORT_FILE, REPORT_WINDOW)?;
    let report = fixture
        .scratch
        .read_to_string(REPORT_FILE)
        .context("read the contender's report")?;
    assert_contender_report(&report)?;

    fixture
        .scratch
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
