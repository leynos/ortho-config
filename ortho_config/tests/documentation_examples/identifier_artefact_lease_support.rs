//! The second-process harness shared by the identifier-artefact lease tests.
//!
//! The regressions in this target all start a second copy of the test binary,
//! give it a scratch directory, and then observe what it does through marker
//! files. They differ in what the second process is asked to do and in how it
//! is torn down, so the spawning, polling and teardown live here rather than
//! being repeated in each regression. Every helper is spawned with the shared
//! supervisor-tree owner: on Unix it leads its own session and group, and on
//! Windows it owns a Job Object. The returned [`Supervisor`] terminates the
//! helper *and* every nested group in its session or job hierarchy, so a
//! helper's nested Cargo cannot outlive the lease it inherited. [`Helper`] runs
//! that teardown when its wait bound expires and from [`Drop`]; a writer
//! orphaned by its exited Cargo stays in the helper's session.

use crate::identifier_artefact_e2e_support::FixtureCargo;
use anyhow::{Result, anyhow};
use std::process::ExitStatus;
use std::time::Duration;
use test_helpers::process::TreeTermination;

use super::process_runner;

#[path = "identifier_artefact_lease_helper_state.rs"]
mod helper_state;

pub(crate) use helper_state::{RetainedTree, TeardownLeaks};
#[path = "identifier_artefact_lease_spawn.rs"]
mod spawn;
#[path = "identifier_artefact_lease_teardown.rs"]
mod teardown;

#[path = "identifier_artefact_lease_paths.rs"]
mod paths;
#[path = "identifier_artefact_lease_waits.rs"]
mod waits;

pub(super) use paths::{
    announced_target, child_test_command, required_scratch, required_scratch_path,
};
pub(super) use teardown::is_wait_timeout;
pub(crate) use teardown::{ConfirmedTeardown, HelperHandles, TeardownState};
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
pub(crate) struct Helper {
    /// The helper's kernel handles, taken when a failed finish retains them.
    ///
    /// A `None` value means the handles were released or deliberately kept by
    /// a caller that received them through [`Helper::finish`](Self::finish).
    handles: Option<HelperHandles>,
    /// Set once the child has been reaped, so teardown does not signal a
    /// process group whose leader's identifier the kernel may have reused.
    pub(super) status: Option<ExitStatus>,
    /// How far supervisor-tree teardown has progressed.
    pub(super) teardown: TeardownState,
    /// How many teardown attempts have run, for retry regressions.
    pub(super) teardown_attempts: usize,
    /// The confirmation recorded by the last successful teardown.
    pub(super) confirmed_teardown: Option<TreeTermination>,
    /// Whether a Windows kill alone drained the whole job.
    pub(super) tree_drained: bool,
    /// The leak record this helper reports a failed drop-time teardown to.
    ///
    /// Tests that need to observe a leaked handle subscribe before the drop;
    /// every other helper leaks without instrumenting a shared counter.
    leaks: Option<TeardownLeaks>,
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

    /// Record leaked handles with `leaks` when this helper's drop fails.
    pub(crate) fn report_leaks_to(&mut self, leaks: TeardownLeaks) {
        self.leaks = Some(leaks);
    }

    /// Whether the helper has nothing left for the drop backstop to stop.
    ///
    /// A confirmed teardown, a Windows kill that drained the job, or a
    /// successful exit all prove no supervised process can still be running.
    pub(super) fn is_finished(&self) -> bool {
        if self.is_confirmed() || self.tree_drained {
            return true;
        }
        self.status.is_some_and(|status| status.success())
    }
}
