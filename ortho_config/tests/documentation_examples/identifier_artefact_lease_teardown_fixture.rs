//! The shared probe fixture for the lease-teardown regressions.
//!
//! The fixture owns the probe, the parent's own lease, and the scratch
//! capability. Its explicit finish releases the parent lease only after a
//! confirmed teardown; a failed finish returns the error while keeping the
//! probe handles and the parent lease alive for the rest of the process.

use super::{LEASE_CONTENDER, NESTED_CARGO_HELPER};
use crate::identifier_artefact_e2e_support::lease::TargetLease;
use crate::identifier_artefact_e2e_support::{FixtureCargo, locate_fixture};
use crate::identifier_artefact_lease_support::RetainedTree;
use crate::identifier_artefact_lease_support::{
    HELPER_STARTUP, Helper, announced_target, wait_for_heartbeat, wait_for_marker,
};
use crate::scenario;
use anyhow::{Context, Result};
use cap_std::{ambient_authority, fs::Dir};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// The probe and the parent handles its regression observes it through.
pub(super) struct ProbeFixture {
    /// The probe process and its supervised tree, until finish takes it.
    probe: Option<Helper>,
    /// The scratch directory shared with the probe.
    pub(super) scratch: Dir,
    /// A capability handle on the leased target, opened during startup.
    target_directory: Option<Dir>,
    /// The parent's own lease, held until a confirmed teardown or returned
    /// with the retained handles when teardown is unconfirmed.
    held_lease: Option<FixtureCargo>,
    /// A lease on a private target, for a regression that must not contend
    /// for the shared fixture target.
    private_lease: Option<TargetLease>,
    /// The private target's path, when the fixture holds one.
    private_target: Option<PathBuf>,
}

impl ProbeFixture {
    /// The probe, while the fixture still owns it.
    pub(super) fn probe_mut(&mut self) -> Result<&mut Helper> {
        self.probe
            .as_mut()
            .context("the probe fixture was already finished")
    }

    /// Release the parent's lease after a confirmed teardown.
    pub(super) fn release_lease(&mut self) {
        drop(self.held_lease.take());
        drop(self.private_lease.take());
    }

    /// The opened target directory, once startup has reached it.
    pub(super) fn target(&self) -> Result<&Dir> {
        self.target_directory
            .as_ref()
            .context("the probe target was not opened during startup")
    }

    /// Finish the probe, returning any handles a failed teardown retains.
    ///
    /// A confirmed teardown releases the parent lease. An unconfirmed one
    /// returns both the probe's handles and the parent's lease to the caller,
    /// so the caller decides how long the target stays held. Dropping the
    /// returned values closes those handles and releases the lease.
    pub(super) fn finish_retaining(&mut self) -> FixtureFinish {
        let Some(probe) = self.probe.take() else {
            return FixtureFinish::Confirmed;
        };
        match probe.finish() {
            Ok(()) => {
                self.release_lease();
                FixtureFinish::Confirmed
            }
            Err(failure) => FixtureFinish::Retained {
                error: failure.error,
                retained: Box::new(RetainedFixture {
                    probe: failure.retained,
                    lease: self.held_lease.take(),
                    private_lease: self.private_lease.take(),
                    private_target: self.private_target.take(),
                }),
                attempts: failure.attempts,
            },
        }
    }
}

/// The result of finishing a probe fixture.
pub(super) enum FixtureFinish {
    /// Teardown was confirmed and the parent lease was released.
    Confirmed,
    /// Teardown was not confirmed; these values keep the target held.
    Retained {
        /// The teardown error.
        error: anyhow::Error,
        /// The probe and parent-lease handles the caller now owns.
        retained: Box<RetainedFixture>,
        /// How many teardown attempts had run when the failure was returned.
        attempts: usize,
    },
}

/// The handles a failed fixture finish retains.
pub(super) struct RetainedFixture {
    /// The probe's retained tree handles.
    probe: RetainedTree,
    /// The parent's lease, when it had not been released already.
    lease: Option<FixtureCargo>,
    /// The private target's lease, when the fixture held one.
    private_lease: Option<TargetLease>,
    /// The private target's path, when the fixture held one.
    private_target: Option<PathBuf>,
}

impl RetainedFixture {
    /// The private target the retained lease still holds, if any.
    pub(super) fn target_directory(&self) -> Option<&Path> {
        self.private_target.as_deref()
    }
}

impl Drop for ProbeFixture {
    fn drop(&mut self) {
        match self.finish_retaining() {
            FixtureFinish::Confirmed => {}
            FixtureFinish::Retained {
                error, retained, ..
            } => {
                // Drop has no caller to hand the retained values to, so leak
                // them deliberately: dropping them would release the lease
                // while an unconfirmed descendant may still write.
                keep_alive(retained);
                report_fixture_failure(&error);
            }
        }
    }
}

/// Keep a value alive for the rest of the process rather than dropping it.
fn keep_alive<T: 'static>(value: T) {
    let _retained: &'static mut T = Box::leak(Box::new(value));
}

/// Report a drop-time fixture failure on standard error.
#[expect(
    clippy::print_stderr,
    reason = "a failure during drop has no caller left to report it to"
)]
fn report_fixture_failure(error: &anyhow::Error) {
    eprintln!("failed to finish the probe fixture: {error:#}");
}

/// Start the probe and wait until its nested writer is producing heartbeats.
pub(super) fn start_probe(scratch: &TempDir) -> Result<ProbeFixture> {
    let scratch_directory = Dir::open_ambient_dir(scratch.path(), ambient_authority())
        .context("open the teardown scratch directory")?;
    let deadline = scenario::deadline();
    let held_lease = locate_fixture(deadline)?
        .lease(deadline, None)
        .context("lease the target for the probe")?;
    let helper = Helper::spawn_adopting(NESTED_CARGO_HELPER, scratch.path(), &held_lease)?;
    // Construct the guard before any startup step that can fail, so a failed
    // wait still runs teardown and retains the parent lease if it is
    // unconfirmed.
    let mut fixture = ProbeFixture {
        probe: Some(helper),
        scratch: scratch_directory,
        target_directory: None,
        held_lease: Some(held_lease),
        private_lease: None,
        private_target: None,
    };
    let probe_handle = fixture
        .probe
        .as_mut()
        .context("the probe fixture was already finished")?;
    wait_for_marker(probe_handle, &fixture.scratch, "lease_held", HELPER_STARTUP)?;
    let target = announced_target(&fixture.scratch)?;
    let target_directory =
        Dir::open_ambient_dir(&target, ambient_authority()).context("open the leased target")?;
    let heartbeat_probe = fixture
        .probe
        .as_mut()
        .context("the probe fixture was already finished")?;
    wait_for_heartbeat(heartbeat_probe, &target_directory, 2, HELPER_STARTUP)?;
    fixture.target_directory = Some(target_directory);
    Ok(fixture)
}

/// Start the contender and wait until it reports that it is contending.
pub(super) fn start_contender(scratch: &TempDir, fixture: &ProbeFixture) -> Result<Helper> {
    let mut contender = Helper::spawn_for(LEASE_CONTENDER, scratch.path())?;
    wait_for_marker(&mut contender, &fixture.scratch, "waiting", HELPER_STARTUP)?;
    Ok(contender)
}

#[cfg(test)]
mod tests {
    //! The failed-teardown retention path.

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
    const PASSIVE_HELPER: &str =
        "identifier_artefact_lease_teardown_tests::helpers::passive_helper";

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
        let lease =
            lease::acquire(&target, deadline).context("lease the private failure target")?;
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
}
