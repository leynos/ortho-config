//! The second-process harness shared by the identifier-artefact lease tests.
//!
//! The regressions in this target all start a second copy of the test binary,
//! give it a scratch directory, and then observe what it does through marker
//! files. They differ in what the second process is asked to do and in how it
//! is torn down, so the spawning, polling and teardown live here rather than
//! being repeated in each regression.
//!
//! Every helper is spawned with the shared supervisor-tree owner. On Unix the
//! wrapper makes the helper a session leader as well as a group leader; on
//! Windows it gives the helper a Job Object. The returned [`Supervisor`] can
//! terminate the helper *and* every nested group in its session or job
//! hierarchy. That second half matters: the helper's own nested Cargo is
//! started through the runner in another group, so killing the helper alone
//! would leave Cargo writing to a target whose inherited lease died with its
//! supervisor. [`Helper`] therefore runs the supervisor-tree teardown when its
//! wait bound expires and from [`Drop`], before any replacement can acquire the
//! target. A writer orphaned by its exited Cargo stays in the helper's session,
//! so the session scan still reaches it.

use crate::identifier_artefact_e2e_support::FixtureCargo;
use anyhow::{Context, Result, anyhow, ensure};
use process_wrap::std::ChildWrapper;
use std::fmt;
use std::process::ExitStatus;
use std::time::{Duration, Instant};
use test_helpers::process::{Supervisor, TreeTermination};

use super::process_runner;

#[path = "identifier_artefact_lease_helper_state.rs"]
mod helper_state;

pub(crate) use helper_state::{RetainedTree, leaked_handle_count};
#[path = "identifier_artefact_lease_spawn.rs"]
mod spawn;

#[path = "identifier_artefact_lease_paths.rs"]
mod paths;
#[path = "identifier_artefact_lease_waits.rs"]
mod waits;

pub(super) use paths::{
    announced_target, child_test_command, required_scratch, required_scratch_path,
};
pub(super) use waits::{
    heartbeat_after, heartbeat_length, report_field, wait_for_heartbeat, wait_for_marker,
};

/// Environment marker telling a helper it receives the parent's lease on stdin.
pub(super) const INHERITED_LEASE_VARIABLE: &str = "IDENTIFIER_LEASE_INHERITED";

/// How long the second process may take to discover and announce the target.
///
/// Discovery runs `cargo metadata`, which can queue behind a busy package-cache
/// lock on a shared host, so this is deliberately much longer than the work
/// itself.
pub(super) const HELPER_STARTUP: Duration = Duration::from_secs(120);

/// How long the second process may take to clean, rebuild, and report once the
/// lease is released.
pub(super) const HELPER_DEADLINE: Duration = Duration::from_secs(900);

/// How long a helper waits for the target lease before reporting failure.
///
/// A helper's parent waits only [`HELPER_STARTUP`] for the helper to announce
/// that it holds the lease, so a helper that spent the scenario allowance
/// queueing for a target another process held would be killed before it could
/// say why. Staying well inside that window leaves time for the helper's own
/// lease diagnostic to reach the parent's output. The cap applies to the wait
/// alone: the build envelope the helper then carries stays at
/// [`HELPER_WORK_BOUND`].
pub(super) const HELPER_LEASE_WAIT: Duration = Duration::from_secs(60);

/// The envelope the second process grants itself, inside [`HELPER_DEADLINE`].
///
/// Only the helper's own runner can turn a nested build's deadline into that
/// build's typed failure diagnostic. The parent can tear the whole tree down,
/// but it cannot report the build's own reason for stopping. Capping the
/// helper's envelope well inside the parent's bound means its supervised Cargo
/// reaches *its* deadline first, is killed and reaped by the runner that owns
/// it, and the helper reports the failure and exits before the parent stops
/// waiting. The parent's supervisor-tree teardown remains the backstop for a
/// helper that is itself wedged or has to be killed.
pub(super) const HELPER_WORK_BOUND: Duration = Duration::from_secs(600);

/// How often the parent polls the second process and its marker files.
pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// The bound on supervisor-tree teardown and on reaping a killed helper.
pub(super) const TEARDOWN: Duration = Duration::from_secs(5);

/// How long a replacement keeps trying while an orphan still holds the lease.
///
/// Long enough for the acquisition loop to poll several times, so a refusal is
/// the lease being held rather than a single unlucky attempt. Only the Unix
/// descendant snapshot observes an orphan: on Windows the helper's Job Object
/// has already terminated the tree it left behind.
#[cfg(unix)]
pub(super) const REFUSAL_WINDOW: Duration = Duration::from_millis(500);

/// How long a replacement may take once the orphan has been terminated.
pub(super) const REPLACEMENT_WINDOW: Duration = Duration::from_secs(10);

/// The file a nested writer appends to inside the leased target.
///
/// Its length is the heartbeat. Each beat is a single one-byte write to an
/// unbuffered handle, so a reader observes a size that only grows while the
/// writer lives; a written counter could be caught half-overwritten.
pub(super) const HEARTBEAT_FILE: &str = ".identifier-artefact.heartbeat";

/// How often a nested writer appends one byte to the heartbeat.
pub(super) const HEARTBEAT_INTERVAL: Duration = Duration::from_millis(50);

/// The second process, owned so a failure cannot leave it running.
///
/// A helper that exits before teardown, for example after an external kill,
/// has already re-parented its nested children; ADR-0037 records that this
/// harness cannot enumerate them afterwards. The target lease still protects
/// a holder, and the supervisor-tree teardown covers every path this harness
/// initiates.
pub(super) struct Helper {
    /// The helper's kernel handles, taken when a failed finish retains them.
    ///
    /// A `None` value means the handles were released or deliberately kept by
    /// a caller that received them through [`Helper::finish`](Self::finish).
    handles: Option<HelperHandles>,
    /// Set once the child has been reaped, so teardown does not signal a
    /// process group whose leader's identifier the kernel may have reused.
    status: Option<ExitStatus>,
    /// How far supervisor-tree teardown has progressed.
    teardown: TeardownState,
    /// How many teardown attempts have run, for retry regressions.
    teardown_attempts: usize,
    /// The confirmation recorded by the last successful teardown.
    confirmed_teardown: Option<TreeTermination>,
    /// Whether a Windows kill alone drained the whole job.
    tree_drained: bool,
}

/// The handles that own the helper and its supervised tree.
pub(super) struct HelperHandles {
    /// The helper and the platform tree wrapper that owns its group or job.
    pub(super) child: Box<dyn ChildWrapper>,
    /// The handle that terminates the helper's whole supervised tree.
    pub(super) tree: Supervisor,
}

/// How far the helper's supervisor-tree teardown has progressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TeardownState {
    /// No teardown has run yet.
    NotAttempted,
    /// Teardown confirmed that the whole tree was empty.
    Confirmed,
    /// The most recent teardown could not confirm completion.
    Failed,
}

impl Helper {
    /// The second process's identifier, while it is alive.
    ///
    /// Unix teardown records this root's descendants before they are
    /// re-parented, and a drop-time regression on either platform proves the
    /// helper itself has stopped, so the identifier is reported everywhere.
    pub(super) fn pid(&self) -> Result<u32> {
        self.handles
            .as_ref()
            .map(|handles| handles.child.id())
            .ok_or_else(|| anyhow!("the second test process was already released"))
    }

    /// The mutable handles, or an error when they were already retained.
    pub(super) fn handles_mut(&mut self) -> Result<&mut HelperHandles> {
        self.handles
            .as_mut()
            .ok_or_else(|| anyhow!("the second test process was already released"))
    }

    /// Reap the child if it has exited, remembering the result.
    ///
    /// Once supervisor-tree teardown has run there is no status left to
    /// cache, so this reports the cached value rather than asking the wrapper
    /// to reap an identifier that is no longer its child.
    pub(super) fn reap_status(&mut self) -> Result<Option<ExitStatus>> {
        if self.teardown != TeardownState::NotAttempted {
            return Ok(self.status);
        }
        if self.status.is_none() {
            let status = self.handles_mut()?.child.try_wait()?;
            self.status = status;
        }
        Ok(self.status)
    }

    /// Wait for the child, refusing to wait unboundedly for a wedged one.
    ///
    /// This only observes: an expired wait returns a [`WaitTimeout`] error and
    /// sends no signal. Use [`expire_and_teardown`](Self::expire_and_teardown)
    /// when the caller must tear the tree down after the bound.
    pub(super) fn wait_for_exit(&mut self, limit: Duration) -> Result<ExitStatus> {
        let deadline = Instant::now() + limit;
        loop {
            if let Some(status) = self.reap_status()? {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                return Err(anyhow::Error::new(WaitTimeout { limit }));
            }
            std::thread::sleep(POLL_INTERVAL);
        }
    }

    /// Wait for the child, tearing the whole tree down on expiry.
    ///
    /// A confirmed teardown is carried as [`ConfirmedTeardown`], so a caller
    /// can assert that the target was released only after the tree stopped. A
    /// teardown that could not confirm completion keeps its evidence and is
    /// marked through the runner's cleanup-incomplete convention.
    pub(super) fn expire_and_teardown(&mut self, limit: Duration) -> Result<ExitStatus> {
        if let Some(report) = self.confirmed_teardown.as_ref().map(duplicate_teardown) {
            return Err(
                anyhow!("the second test process tree was already torn down")
                    .context(ConfirmedTeardown(report)),
            );
        }
        match self.wait_for_exit(limit) {
            Ok(status) => Ok(status),
            Err(error) if is_wait_timeout(&error) => {
                let timeout = anyhow!("the second test process did not exit within {limit:?}");
                match self.terminate_tree() {
                    Ok(report) => Err(timeout.context(ConfirmedTeardown(report))),
                    Err(teardown) => Err(process_runner::incomplete_cleanup(timeout.context(
                        format!("supervisor-tree teardown was not confirmed: {teardown:#}"),
                    ))),
                }
            }
            Err(error) => Err(error),
        }
    }

    /// Terminate the helper's whole supervised tree and report the confirmation.
    ///
    /// A confirmed teardown is not repeated. A failed one stays retryable so
    /// [`Drop`] can make one recovery attempt while the platform still holds
    /// the lease. The root must still be unreaped, which is the state
    /// [`expire_and_teardown`](Self::expire_and_teardown) is in when its bound
    /// expires.
    pub(super) fn terminate_tree(&mut self) -> Result<TreeTermination> {
        ensure!(
            self.teardown != TeardownState::Confirmed,
            "supervisor-tree teardown was already confirmed for the second test process",
        );
        self.teardown_attempts = self.teardown_attempts.saturating_add(1);
        let handles = self.handles_mut()?;
        let outcome = handles
            .tree
            .terminate(handles.child.as_mut(), TEARDOWN)
            .context("terminate the second test process tree");
        match outcome {
            Ok(report) => {
                self.teardown = TeardownState::Confirmed;
                self.confirmed_teardown = Some(duplicate_teardown(&report));
                Ok(report)
            }
            Err(error) => {
                self.teardown = TeardownState::Failed;
                Err(error)
            }
        }
    }

    /// Kill the helper without waiting for the tree it may have started.
    ///
    /// On Unix the helper leads its own process group, so this reaches the
    /// helper alone; its nested build survives. On Windows the shared wrapper's
    /// Job Object owns the hierarchy, so terminating the job reaches the
    /// nested build too.
    pub(super) fn kill_alone(&mut self) -> Result<()> {
        ensure!(
            self.status.is_none(),
            "the second test process had already exited before it was killed",
        );
        self.handles_mut()?
            .child
            .start_kill()
            .context("kill the second test process")?;
        let _status = self.wait_for_exit(TEARDOWN)?;
        // On Windows the shared Job Object terminates every process beneath
        // the root, so a completed wait has already drained the whole tree.
        #[cfg(windows)]
        {
            self.tree_drained = true;
        }
        Ok(())
    }

    /// Whether the helper has nothing left for the drop backstop to stop.
    ///
    /// A confirmed teardown, a Windows kill that drained the job, or a
    /// successful exit all prove no supervised process can still be running.
    fn is_finished(&self) -> bool {
        if self.is_confirmed() || self.tree_drained {
            return true;
        }
        self.status.is_some_and(|status| status.success())
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        // A successful helper has finished its own supervised work. An
        // unsuccessful one may have exited while its nested tree was still
        // unconfirmed, so it still needs the backstop teardown (which reports
        // that the reaped root cannot be confirmed).
        if self.handles.is_none() {
            return;
        }
        if self.is_finished() {
            return;
        }
        let root = self.handles.as_ref().map(|handles| handles.child.id());
        if let Err(error) = self.terminate_tree() {
            report_teardown_failure(root, &error);
            // Drop has no caller to receive an explicit retained value, so the
            // handles are leaked deliberately: dropping them would close the
            // inherited lease while an unconfirmed descendant may still write.
            self.leak_handles();
        }
    }
}

/// A timeout error that also carries a confirmed supervisor-tree teardown.
#[derive(Debug)]
pub(super) struct ConfirmedTeardown(pub(super) TreeTermination);

impl fmt::Display for ConfirmedTeardown {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "supervisor-tree teardown confirmed: {}", self.0)
    }
}

impl std::error::Error for ConfirmedTeardown {}

/// The second process did not exit within its wait bound.
#[derive(Debug)]
pub(super) struct WaitTimeout {
    /// The bound that expired.
    limit: Duration,
}

impl fmt::Display for WaitTimeout {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "the second test process did not exit within {:?}",
            self.limit,
        )
    }
}

impl std::error::Error for WaitTimeout {}

/// Whether `error` is an expired wait rather than another failure.
pub(super) fn is_wait_timeout(error: &anyhow::Error) -> bool {
    error
        .chain()
        .any(|cause| cause.downcast_ref::<WaitTimeout>().is_some())
}

/// A second copy of a teardown report for the stored confirmation.
///
/// `TreeTermination` is `Copy` on Windows, where it carries the job's active
/// process count, and owns its group lists on Unix. A platform helper keeps
/// each representation without a clone on the copy type.
#[cfg(windows)]
fn duplicate_teardown(report: &TreeTermination) -> TreeTermination {
    *report
}

/// A second copy of a teardown report for the stored confirmation.
///
/// `TreeTermination` is `Copy` on Windows, where it carries the job's active
/// process count, and owns its group lists on Unix. A platform helper keeps
/// each representation without a clone on the copy type.
#[cfg(not(windows))]
fn duplicate_teardown(report: &TreeTermination) -> TreeTermination {
    report.clone()
}

/// Say on standard error why a drop-time teardown could not be confirmed.
///
/// A failure during drop has no caller left to return to, and the target lease
/// still protects the build in that case. Reporting it is what keeps the
/// leftover visible instead of silently claiming a clean teardown.
#[expect(
    clippy::print_stderr,
    reason = "a failure during drop has no caller left to report it to"
)]
fn report_teardown_failure(root: Option<u32>, error: &anyhow::Error) {
    let category = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<std::io::Error>())
        .map_or_else(
            || "unconfirmed teardown".to_owned(),
            |io| format!("{:?}", io.kind()),
        );
    eprintln!("failed to terminate the second test process tree (root {root:?}): {category}");
}
