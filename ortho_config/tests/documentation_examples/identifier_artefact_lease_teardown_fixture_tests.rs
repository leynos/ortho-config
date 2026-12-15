//! The failed-teardown and drop-path regressions for the lease fixture.
//!
//! These cases prove the fixture's explicit finish and drop-time handling: an
//! unconfirmed teardown retains the lease, a confirmed one releases it, and a
//! live helper is stopped before its lease is released. Each scenario leases a
//! target private to itself, so it never competes with the real-Cargo
//! regressions for the shared identifier-artefact lease.

use super::{FixtureFinish, ProbeFixture, RetainedFixture};
use crate::identifier_artefact_e2e_support::{is_lease_busy, lease, locate_fixture};
use crate::identifier_artefact_lease_support::Helper;
use crate::identifier_artefact_lease_support::{TEARDOWN, leaked_handle_count};
use crate::process_liveness::process_is_active;
use crate::scenario;
use anyhow::{Context, Result, bail, ensure};
use cap_std::{ambient_authority, fs::Dir};
use serial_test::serial;
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// The qualified name of the passive helper.
const PASSIVE_HELPER: &str = "identifier_artefact_lease_teardown_tests::helpers::passive_helper";

#[test]
#[serial]
fn a_failed_teardown_retains_the_parent_lease() -> Result<()> {
    let scratch = TempDir::new().context("create the failure scratch directory")?;
    let deadline = scenario::deadline();
    let mut fixture = start_failing_fixture(&scratch, deadline)?;
    let retained = fail_probe_teardown(&mut fixture)?;
    assert_retained_lease(&retained)?;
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
    assert_target_acquirable(deadline)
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

/// The target is acquirable once the retained handles are dropped.
fn assert_target_acquirable(deadline: Instant) -> Result<()> {
    let reopened = locate_fixture(deadline)?
        .lease_within(deadline, Duration::ZERO, None)
        .context("dropping the retained handles should release the target")?;
    drop(reopened);
    Ok(())
}

#[test]
#[serial]
fn dropping_a_live_fixture_stops_the_helper_and_releases_the_parent_lease() -> Result<()> {
    let scratch = TempDir::new().context("create the drop scratch directory")?;
    let deadline = scenario::deadline();
    let mut fixture = start_passive_fixture(&scratch, deadline)?;
    let root = fixture.probe_mut()?.pid()?;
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
    assert_target_acquirable(deadline)
}

#[test]
#[serial]
fn dropping_an_unconfirmed_helper_leaks_its_handles() -> Result<()> {
    let scratch = TempDir::new().context("create the leak scratch directory")?;
    let mut helper = Helper::spawn_for(PASSIVE_HELPER, scratch.path())?;
    helper.kill_alone()?;
    let before = leaked_handle_count();
    drop(helper);
    ensure!(
        leaked_handle_count() > before,
        "an unconfirmed drop must leak its handles rather than release them",
    );
    Ok(())
}
