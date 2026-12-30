//! The failed-teardown and drop-path regressions for the lease fixture.
//!
//! These cases prove the fixture's explicit finish and drop-time handling: an
//! unconfirmed teardown retains the lease, a confirmed one releases it, and a
//! live helper is stopped before its lease is released. Each scenario leases a
//! target private to itself, so it never competes with the real-Cargo
//! regressions for the shared identifier-artefact lease.

use super::{FixtureFinish, ProbeFixture, RetainedFixture};
use crate::identifier_artefact_e2e_support::{is_lease_busy, lease};
use crate::identifier_artefact_lease_support::Helper;
use crate::identifier_artefact_lease_support::{
    ConfirmedTeardown, HELPER_DEADLINE, HELPER_STARTUP, TEARDOWN, leaked_handle_count,
    report_field, wait_for_marker,
};
use crate::process_liveness::process_is_active;
use crate::process_runner;
use crate::scenario;
use anyhow::{Context, Result, bail, ensure};
use cap_std::{ambient_authority, fs::Dir};
use serial_test::serial;
use std::path::Path;
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// The qualified name of the passive helper.
const PASSIVE_HELPER: &str = "identifier_artefact_lease_teardown_tests::helpers::passive_helper";

/// The qualified name of the private-target lease contender helper.
const PRIVATE_LEASE_CONTENDER: &str =
    "identifier_artefact_lease_teardown_tests::helpers::private_lease_contender";

/// Assert a passive fixture's timeout carries a confirmed teardown.
///
/// The passive helper runs no nested Cargo build, so only its own process
/// group is signalled; the real-Cargo assertion's two-group requirement does
/// not apply here.
fn assert_passive_teardown_confirmed(error: &anyhow::Error) -> Result<()> {
    let teardown = error.downcast_ref::<ConfirmedTeardown>().with_context(|| {
        format!("the timeout should carry a confirmed teardown report: {error:#}")
    })?;
    #[cfg(unix)]
    {
        ensure!(
            teardown.0.survivors().is_empty(),
            "a confirmed teardown reports no survivors: {}",
            teardown.0,
        );
        ensure!(
            !teardown.0.signalled_groups().is_empty(),
            "teardown signals the probe group: {}",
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

/// A repeated teardown request after confirmation is reported as confirmed.
#[test]
#[serial]
fn a_second_teardown_after_confirmation_keeps_the_confirmed_evidence() -> Result<()> {
    let scratch = TempDir::new().context("create the repeat-teardown scratch directory")?;
    // The passive helper sleeps, so the zero-limit wait expires and the
    // first teardown confirms the tree. The fixture's private lease is
    // then held until this test releases it.
    let mut fixture = start_passive_fixture(&scratch, scenario::deadline())?;
    {
        let probe = fixture.probe_mut()?;
        let error = probe
            .expire_and_teardown(Duration::ZERO)
            .err()
            .context("a zero-limit wait should report a timeout")?;
        assert_passive_teardown_confirmed(&error)?;
        ensure!(
            probe.is_confirmed(),
            "the first teardown should confirm the tree",
        );

        let repeated = probe
            .expire_and_teardown(Duration::ZERO)
            .err()
            .context("a repeated teardown must still report the confirmed teardown")?;
        assert_passive_teardown_confirmed(&repeated)?;
        ensure!(
            !process_runner::cleanup_incomplete(&repeated),
            "a confirmed teardown must not be reclassified as incomplete cleanup:\n{repeated:#}",
        );
    }
    fixture.release_lease();
    Ok(())
}

#[test]
#[serial]
fn a_failed_teardown_retains_the_parent_lease() -> Result<()> {
    let scratch = TempDir::new().context("create the failure scratch directory")?;
    let deadline = scenario::deadline();
    let mut fixture = start_failing_fixture(&scratch, deadline)?;
    let retained = fail_probe_teardown(&mut fixture)?;
    assert_retained_lease(&retained)?;
    ensure!(
        matches!(fixture.finish_retaining(), FixtureFinish::AlreadyFinished),
        "a second fixture finish should report that the probe was already consumed",
    );
    let target = retained
        .target_directory()
        .context("the failed finish should return the retained target")?
        .to_path_buf();
    // Taking the handles out and dropping them releases both values, so
    // this test does not poison the shared fixture for the rest of the
    // binary.
    let RetainedFixture {
        probe: retained_probe,
        lease: retained_lease,
        private_lease,
        ..
    } = retained;
    drop(retained_probe.into_inner());
    drop(retained_lease);
    drop(private_lease);
    assert_target_acquirable(&target)
}

/// Start a passive helper on a target private to this regression.
///
/// The drop path needs a live helper that holds a lease, not the shared
/// fixture target. A private target keeps this scenario from competing
/// with the real-Cargo regressions for the one shared lease, which would
/// otherwise starve whichever helper acquired it second.
fn start_passive_fixture(scratch: &TempDir, deadline: Instant) -> Result<ProbeFixture> {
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

/// Start a passive helper on a private target for the failure path.
///
/// The regression proves that an unconfirmed teardown retains the lease;
/// it never builds the fixture, so it leases a target private to its own
/// scenario and does not compete with the real-Cargo regressions.
fn start_failing_fixture(scratch: &TempDir, deadline: Instant) -> Result<ProbeFixture> {
    let scratch_directory = Dir::open_ambient_dir(scratch.path(), ambient_authority())
        .context("open the failure scratch directory")?;
    let target = scratch.path().join("failure-target");
    let lease = lease::acquire(&target, deadline).context("lease the private failure target")?;
    let helper = Helper::spawn_for(PASSIVE_HELPER, scratch.path())?;
    Ok(ProbeFixture {
        probe: Some(helper),
        scratch: scratch_directory,
        target_directory: None,
        held_lease: None,
        private_lease: Some(lease),
        private_target: Some(target),
    })
}

/// Kill the helper, then prove the explicit finish retains both handles.
fn fail_probe_teardown(fixture: &mut ProbeFixture) -> Result<RetainedFixture> {
    // Killing the helper alone reaps its root, so the fixture's teardown
    // can no longer confirm the tree.
    fixture.probe_mut()?.kill_alone()?;
    let probe = fixture.probe_mut()?;
    let ensure_error = probe
        .ensure_teardown()
        .expect_err("a reaped root cannot confirm the tree");
    ensure!(
        !ensure_error.to_string().is_empty(),
        "ensure_teardown should return the teardown diagnostic",
    );
    ensure!(
        probe.teardown_failed(),
        "a failed teardown is visible through teardown_failed",
    );
    ensure!(
        probe.teardown_attempts() == 1,
        "ensure_teardown should make the first teardown attempt",
    );
    let outcome = fixture.finish_retaining();
    let FixtureFinish::Retained {
        error,
        retained,
        attempts,
    } = outcome
    else {
        bail!("a reaped root cannot confirm the tree");
    };
    ensure!(
        !error.to_string().is_empty(),
        "the failed finish should carry its teardown diagnostic",
    );
    ensure!(
        attempts == 2,
        "the explicit finish should retry the failed teardown",
    );
    ensure!(
        fixture.probe.is_none(),
        "the failed finish must take the retained probe handles",
    );
    Ok(*retained)
}

/// The retained parent lease still refuses a replacement.
fn assert_retained_lease(retained: &RetainedFixture) -> Result<()> {
    let target = retained
        .target_directory()
        .context("the failed finish should return the retained target")?;
    ensure!(
        retained.private_lease.is_some(),
        "the failed finish should return the parent lease it retained",
    );
    let lease_error = lease::acquire(target, Instant::now())
        .err()
        .context("the retained parent lease must keep the target held")?;
    ensure!(
        is_lease_busy(&lease_error),
        "the retained lease refuses a replacement: {lease_error:#}",
    );
    Ok(())
}

/// The scenario's private target is acquirable once the handles are dropped.
///
/// Only the private target this scenario leased is checked. Lease contention
/// with another test's shared target would make this assertion fail for a
/// reason unrelated to the teardown it is meant to prove. A retained handle
/// that still refused the target would otherwise consume the whole scenario
/// envelope, so the reacquisition uses the teardown bound.
fn assert_target_acquirable(target: &Path) -> Result<()> {
    let reopened = lease::acquire(target, Instant::now() + TEARDOWN)
        .context("dropping the retained handles should release the target")?;
    drop(reopened);
    Ok(())
}

#[test]
#[serial]
fn dropping_a_live_fixture_stops_the_helper_and_releases_the_parent_lease() -> Result<()> {
    let scratch = TempDir::new().context("create the drop scratch directory")?;
    let scratch_directory = Dir::open_ambient_dir(scratch.path(), ambient_authority())
        .context("open the drop scratch directory")?;
    let deadline = scenario::deadline();
    let mut fixture = start_passive_fixture(&scratch, deadline)?;
    let root = fixture.probe_mut()?.pid()?;
    let target = fixture
        .private_target
        .clone()
        .context("the drop fixture should lease a private target")?;
    scratch_directory
        .write("target.txt", target.display().to_string())
        .context("announce the drop fixture target")?;
    scratch_directory
        .write("writer_pid", root.to_string())
        .context("announce the drop fixture root")?;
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
        super::super::REPORT_FILE,
        HELPER_STARTUP,
    )?;
    let report = scratch_directory
        .read_to_string(super::super::REPORT_FILE)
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

#[test]
#[serial]
fn dropping_an_unconfirmed_helper_leaks_its_handles() -> Result<()> {
    let scratch = TempDir::new().context("create the leak scratch directory")?;
    let mut helper = Helper::spawn_for(PASSIVE_HELPER, scratch.path())?;
    helper.kill_alone()?;
    let before = leaked_handle_count();
    drop(helper);
    #[cfg(unix)]
    ensure!(
        leaked_handle_count() > before,
        "an unconfirmed drop must leak its handles rather than release them",
    );
    #[cfg(windows)]
    ensure!(
        leaked_handle_count() == before,
        "a dropped helper whose Job Object already drained must not leak handles",
    );
    Ok(())
}
