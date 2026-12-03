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
use cap_std::{ambient_authority, fs::Dir};
use process_wrap::std::{ChildWrapper, CommandWrap};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};
use test_helpers::process::spawn_guard::SpawnGuard;
use test_helpers::process::tree;
use test_helpers::process::{Supervisor, TreeTermination};

use super::process_runner;

#[path = "identifier_artefact_lease_waits.rs"]
mod waits;

pub(super) use waits::{
    heartbeat_after, heartbeat_length, report_field, wait_for_heartbeat, wait_for_marker,
};

/// Environment variable naming the scratch directory shared with the child.
pub(super) const SCRATCH_VARIABLE: &str = "IDENTIFIER_LEASE_SCRATCH";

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
/// has already re-parented its nested children; ADR-0033 records that this
/// harness cannot enumerate them afterwards. The target lease still protects
/// a holder, and the supervisor-tree teardown covers every path this harness
/// initiates.
pub(super) struct Helper {
    /// The helper and the platform tree wrapper that owns its group or job.
    ///
    /// A failed teardown takes and leaks this handle so the wrapper's drop
    /// cannot signal the root after the failure has been reported.
    child: Option<Box<dyn ChildWrapper>>,
    /// The handle that terminates the helper's whole supervised tree.
    tree: Supervisor,
    /// Set once the child has been reaped, so teardown does not signal a
    /// process group whose leader's identifier the kernel may have reused.
    status: Option<ExitStatus>,
    /// How far supervisor-tree teardown has progressed.
    teardown: TeardownState,
    /// The scratch directory the helper was given, for failure reports.
    scratch: PathBuf,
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
    /// Start `test_name` from this binary as the root of a tree this test can
    /// kill.
    ///
    /// `test_name` is the child test's name, qualified by its module path, as
    /// `--exact` requires.
    pub(super) fn spawn_for(test_name: &str, scratch: &Path) -> Result<Self> {
        Self::spawn_for_with_stdin(test_name, scratch, None)
    }

    /// Start `test_name`, optionally handing it an inherited handle on stdin.
    ///
    /// The lease-inheritance regression passes a duplicate of the target lease
    /// this way: the child keeps the lease held after this process drops its own
    /// handle, which is exactly the ordering an interrupted nested build needs.
    pub(super) fn spawn_for_with_stdin(
        test_name: &str,
        scratch: &Path,
        stdin: Option<Stdio>,
    ) -> Result<Self> {
        let mut command = child_test_command(test_name, scratch)?;
        if let Some(handle) = stdin {
            command.stdin(handle);
        }
        Self::spawn_command(command, scratch)
    }

    /// Start a helper that adopts a lease the parent already holds.
    ///
    /// The helper receives a duplicate of the parent's lease handle on stdin
    /// and passes the same handle to its nested Cargo. The parent keeps its
    /// own handle until teardown is confirmed.
    pub(super) fn spawn_adopting(
        test_name: &str,
        scratch: &Path,
        cargo: &FixtureCargo,
    ) -> Result<Self> {
        let mut command = child_test_command(test_name, scratch)?;
        command.env(INHERITED_LEASE_VARIABLE, "1");
        command.stdin(cargo.inherited_lease()?);
        Self::spawn_command(command, scratch)
    }

    /// Wrap and spawn one prepared helper command.
    fn spawn_command(command: Command, scratch: &Path) -> Result<Self> {
        let mut wrapped = CommandWrap::from(command);
        // Install the guard and the tree owner in the runner's order, so a
        // wrapper failure cannot leave a spawned root unsupervised.
        let guard = SpawnGuard::new();
        guard.install(&mut wrapped);
        let tree = tree::configure_session(&mut wrapped);
        let child = process_runner::finish_wrapped_spawn(&mut wrapped, &guard)
            .context("start the second test process")?;
        Ok(Self {
            child: Some(child),
            tree,
            status: None,
            teardown: TeardownState::NotAttempted,
            scratch: scratch.to_path_buf(),
        })
    }

    /// The second process's identifier, while it is alive.
    ///
    /// Only Unix teardown needs it: Windows relies on the helper's Job Object
    /// and never records descendants.
    #[cfg(unix)]
    pub(super) fn pid(&self) -> Result<u32> {
        self.child
            .as_ref()
            .map(|child| child.id())
            .ok_or_else(|| anyhow!("the second test process was already released"))
    }

    /// Reap the child if it has exited, remembering the result.
    ///
    /// Once supervisor-tree teardown has run there is no status left to
    /// cache, so this reports the cached value rather than asking the wrapper
    /// to reap an identifier that is no longer its child.
    pub(super) fn try_status(&mut self) -> Result<Option<ExitStatus>> {
        if self.teardown != TeardownState::NotAttempted {
            return Ok(self.status);
        }
        if self.status.is_none() {
            let child = self
                .child
                .as_mut()
                .ok_or_else(|| anyhow!("the second test process was already released"))?;
            self.status = child.try_wait()?;
        }
        Ok(self.status)
    }

    /// Wait for the child, refusing to wait unboundedly for a wedged one.
    ///
    /// An expired wait tears the whole supervised tree down before it returns.
    /// The caller's next leaseholder must not find a build still writing to
    /// the target while the helper's own handle has already closed.
    pub(super) fn await_exit(&mut self, limit: Duration) -> Result<ExitStatus> {
        let deadline = Instant::now() + limit;
        loop {
            if let Some(status) = self.try_status()? {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                return Err(self.missed_exit(limit));
            }
            std::thread::sleep(POLL_INTERVAL);
        }
    }

    /// Terminate the helper's whole supervised tree and report the confirmation.
    ///
    /// A confirmed teardown is not repeated. A failed one stays retryable so
    /// [`Drop`] can make one recovery attempt while the platform still holds
    /// the lease. The root must still be unreaped, which is the state
    /// [`await_exit`](Self::await_exit) is in when its bound expires.
    pub(super) fn terminate_tree(&mut self) -> Result<TreeTermination> {
        ensure!(
            self.teardown != TeardownState::Confirmed,
            "supervisor-tree teardown was already confirmed for the second test process",
        );
        let child = self
            .child
            .as_mut()
            .ok_or_else(|| anyhow!("the second test process was already released"))?;
        match self
            .tree
            .terminate(child.as_mut(), TEARDOWN)
            .context("terminate the second test process tree")
        {
            Ok(report) => {
                self.teardown = TeardownState::Confirmed;
                Ok(report)
            }
            Err(error) => {
                self.teardown = TeardownState::Failed;
                Err(error)
            }
        }
    }

    /// Build the timeout error, attaching the teardown outcome.
    ///
    /// A confirmed teardown is carried as [`ConfirmedTeardown`], so a caller
    /// can assert that the target was released only after the tree stopped. A
    /// teardown that could not confirm completion keeps its evidence and is
    /// marked through the runner's cleanup-incomplete convention.
    fn missed_exit(&mut self, limit: Duration) -> anyhow::Error {
        let timeout = anyhow!("the second test process did not exit within {limit:?}");
        match self.terminate_tree() {
            Ok(report) => timeout.context(ConfirmedTeardown(report)),
            Err(error) => process_runner::incomplete_cleanup(timeout.context(format!(
                "supervisor-tree teardown was not confirmed: {error:#}"
            ))),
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
        self.child
            .as_mut()
            .ok_or_else(|| anyhow!("the second test process was already released"))?
            .start_kill()
            .context("kill the second test process")?;
        let _status = self.await_exit(TEARDOWN)?;
        Ok(())
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        // A successful helper has finished its own supervised work. An
        // unsuccessful one may have exited while its nested tree was still
        // unconfirmed, so it still needs the backstop teardown (which reports
        // that the reaped root cannot be confirmed).
        if self.teardown == TeardownState::Confirmed
            || self.status.is_some_and(|status| status.success())
        {
            return;
        }
        if let Err(error) = self.terminate_tree() {
            // A failed teardown leaves the root stopped or suspended while it
            // still owns the lease. Leak the child wrapper so its drop cannot
            // signal the root group, and keep one supervisor handle alive so
            // the Windows job cannot close underneath the suspended root.
            // Process exit releases the Windows job handle; a stopped Unix
            // root keeps its inherited lease until it is terminated.
            let root = self.child.as_ref().map(|child| child.id());
            if let Some(child) = self.child.take() {
                std::mem::forget(child);
            }
            std::mem::forget(self.tree.clone());
            report_teardown_failure(root, &self.scratch, &error);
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

/// Say on standard error why a drop-time teardown could not be confirmed.
///
/// A failure during drop has no caller left to return to, and the target lease
/// still protects the build in that case. Reporting it is what keeps the
/// leftover visible instead of silently claiming a clean teardown.
#[expect(
    clippy::print_stderr,
    reason = "a failure during drop has no caller left to report it to"
)]
fn report_teardown_failure(root: Option<u32>, scratch: &Path, error: &anyhow::Error) {
    let target = Dir::open_ambient_dir(scratch, ambient_authority())
        .ok()
        .and_then(|directory| directory.read_to_string("target.txt").ok());
    eprintln!(
        "failed to terminate the second test process tree (root {root:?}, target {}): {error:#}",
        target.as_deref().unwrap_or("<not announced>"),
    );
}

/// The scratch directory named by the parent, as a path.
pub(super) fn required_scratch_path() -> Result<PathBuf> {
    let path = std::env::var_os(SCRATCH_VARIABLE)
        .with_context(|| format!("{SCRATCH_VARIABLE} should name the scratch directory"))?;
    Ok(PathBuf::from(path))
}

/// Read the target path the helper announced before leasing it.
pub(super) fn announced_target(scratch: &Dir) -> Result<PathBuf> {
    Ok(PathBuf::from(
        scratch
            .read_to_string("target.txt")
            .context("read the leased target path")?
            .trim(),
    ))
}

/// Open the scratch directory named by the parent.
pub(super) fn required_scratch() -> Result<Dir> {
    let path = required_scratch_path()?;
    Dir::open_ambient_dir(&path, ambient_authority())
        .with_context(|| format!("open the scratch directory {}", path.display()))
}

/// Run `test_name` from this binary as an ignored child test.
///
/// `test_name` is qualified by its module path, as `--exact` requires.
pub(super) fn child_test_command(test_name: &str, scratch: &Path) -> Result<Command> {
    let executable = std::env::current_exe().context("the test binary should have a path")?;
    let mut command = Command::new(executable);
    command
        .args([
            "--ignored",
            "--exact",
            "--quiet",
            "--nocapture",
            "--test-threads=1",
            test_name,
        ])
        .env(SCRATCH_VARIABLE, scratch);
    Ok(command)
}
