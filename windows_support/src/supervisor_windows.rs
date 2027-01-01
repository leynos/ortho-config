//! Confirmed termination of a supervised Windows Job Object tree.
//!
//! The wrapper's outer Job Object is created with
//! `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` and no breakaway limit. A nested job a
//! supervisor creates therefore remains in the hierarchy: Windows 8 and later
//! allow the assignment, and older hosts fail it closed.
//!
//! Termination is ordered so the lease holder survives its descendants. The
//! supervised root is suspended first; it keeps its inherited lease handle
//! open while the job's other processes are terminated and the job's process
//! list drains. Only then is the root's job terminated. Windows documents
//! that terminating a nested hierarchy starts with the child job at the
//! bottom, so the root's own entry goes last even where the parent's process
//! list does not expose nested members. A child that appears between the last
//! empty check and the final termination is still in the job and is killed by
//! it, so the lease cannot be reacquired while a writer from the tree is
//! still running.
//!
//! A failure after the suspension leaves the root suspended and holding the
//! lease. The caller must keep the job handle alive until it can report the
//! unconfirmed teardown; dropping the last handle would trigger
//! `KILL_ON_JOB_CLOSE` and release the lease.

use super::control::ProcessId;
use super::job::{job_process_ids, terminate_and_wait_process};
use super::lease::SpawnLease;
use super::threads::suspend_root_threads;
use super::{RootHandle, active_processes, as_handle, terminate_job, windows_api_error};
use process_wrap::std::ChildWrapper;
use std::io;
use std::os::windows::io::OwnedHandle;
use std::os::windows::process::ExitStatusExt;
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};

#[path = "supervisor_windows_spawn.rs"]
mod spawn;

pub(in crate::tree) use spawn::spawn_command;

/// How often a teardown re-checks the job's active-process count.
const POLL_INTERVAL: Duration = Duration::from_millis(10);

pub use crate::TreeTermination;

/// A handle that terminates the whole tree of one spawned command.
///
/// [`configure`](super::configure) returns this value before the command is
/// spawned. It records the root identifier when that spawn completes and shares
/// the single owned job handle with the command wrapper and the child wrapper,
/// so the job's kill-on-close backstop fires when all three owners are dropped.
#[derive(Debug, Clone, Default)]
pub struct Supervisor {
    /// The outer job handle, shared with the child wrapper.
    job: Arc<Mutex<Option<OwnedHandle>>>,
    /// The root process and a retained handle, recorded when the wrapped
    /// command spawned.
    root: Arc<Mutex<Option<RootHandle>>>,
    /// The lease of the spawn invocation in progress, shared with the owner
    /// of the command that [`configure`](super::configure) wrapped.
    ///
    /// The spawner opens a fresh invocation lease before the hook chain runs
    /// and closes it when the chain returns. Only an owner holding the same
    /// lease can acknowledge that invocation from `pre_spawn`, and the
    /// spawner consumes the acknowledgement before starting a process. A
    /// direct `CommandWrap::spawn` finds no open lease and is refused, and an
    /// unconfigured command handed this supervisor leaves the lease
    /// unacknowledged.
    spawn_lease: Arc<SpawnLease>,
    /// Whether a previous attempt already called `TerminateJobObject`.
    ///
    /// A retry after a failed confirmation must resume confirmation rather
    /// than suspend an already-exited root again: `suspend_root_threads`
    /// rejects a root with no enumerated threads, which would make a completed
    /// termination impossible to confirm.
    termination_requested: Arc<AtomicBool>,
}

impl Supervisor {
    /// Create a supervisor that has not observed a job yet.
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// The job handle shared with the wrapper that will spawn the child.
    pub(super) fn shared_job(&self) -> Arc<Mutex<Option<OwnedHandle>>> {
        Arc::clone(&self.job)
    }

    /// The root slot shared with the wrapper that records the spawned child.
    pub(super) fn shared_root(&self) -> Arc<Mutex<Option<RootHandle>>> {
        Arc::clone(&self.root)
    }

    /// The invocation lease shared with the owner that must acknowledge it.
    pub(super) fn shared_spawn_lease(&self) -> Arc<SpawnLease> {
        Arc::clone(&self.spawn_lease)
    }

    /// The recorded root identifier, if a spawn completed.
    fn root(&self) -> io::Result<ProcessId> {
        (*lock(&self.root))
            .as_ref()
            .map(|recorded| ProcessId::new(recorded.pid()))
            .ok_or_else(|| {
                io::Error::other("the supervised root was never recorded; no spawn completed")
            })
    }

    /// A copy of the retained root handle used for authoritative exit
    /// observation.
    fn root_handle(&self) -> io::Result<OwnedHandle> {
        (*lock(&self.root))
            .as_ref()
            .ok_or_else(|| {
                io::Error::other("the supervised root was never recorded; no spawn completed")
            })?
            .handle()
    }

    /// Suspend the root, terminate its descendants, then terminate the job
    /// and confirm that its whole hierarchy is empty.
    ///
    /// The root stays suspended and holds its inherited lease while the job's
    /// other processes are terminated and their entries leave the job's
    /// process list. `TerminateJobObject` then kills the root (and any child
    /// that appeared after the last list); confirmation waits for both the
    /// exit of the root process handle retained at spawn and a zero aggregated
    /// active count, because the count can reach zero before the root handle
    /// signals.
    ///
    /// The retained handle, not the caller-supplied wrapper's `try_wait`, is
    /// the root-exit observation: a safe `ChildWrapper` implementation can
    /// report any status, and a false exit must not confirm the teardown.
    ///
    /// A failure after the suspension leaves the root suspended; the caller
    /// must keep a job handle alive so the lease stays held until the failure
    /// has been reported.
    ///
    /// # Errors
    ///
    /// Returns an error when no job was recorded, the root cannot be
    /// suspended, a descendant cannot be terminated, the job cannot be
    /// terminated or queried, the root cannot be reaped, or the budget expires
    /// with descendants, the root still active, or the root exit unconfirmed.
    pub fn terminate(
        &self,
        child: &mut dyn ChildWrapper,
        budget: Duration,
    ) -> io::Result<TreeTermination> {
        let job = self.job_handle()?;
        let deadline = Instant::now().checked_add(budget).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "teardown budget is out of range",
            )
        })?;
        let root = self.root()?;
        let child_root = child.id();
        if child_root != root.raw() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    concat!(
                        "the child process {child_root} does not match the ",
                        "supervised root {root}; create a new CommandWrap for each spawn",
                    ),
                    child_root = child_root,
                    root = root.raw(),
                ),
            ));
        }
        if !self.termination_requested.load(Ordering::Acquire) {
            // The suspended root cannot start another process and still holds
            // its lease, so no replacement can acquire the target while its
            // descendants are being terminated.
            suspend_root_threads(root, deadline).map_err(|error| {
                io::Error::new(error.kind(), format!("suspending the root failed: {error}"))
            })?;
            wait_for_descendants(&job, root, budget, deadline).map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!("draining descendants failed: {error}"),
                )
            })?;
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    concat!(
                        "the supervised root remains suspended with its lease; ",
                        "the teardown budget expired before the job was terminated",
                    ),
                ));
            }
            terminate_job(&job)?;
            self.termination_requested.store(true, Ordering::Release);
        }
        let root_process = self.root_handle()?;
        loop {
            // Observe the root's exit on the handle retained at spawn time
            // rather than through the caller-supplied wrapper: a safe
            // `ChildWrapper` implementation can report any `try_wait` status,
            // and the lease must not be reported released on a false exit.
            let root_exited = observe_root_exit(&root_process)?;
            let active = active_processes(&job)?;
            if let Some(report) = TreeTermination::confirmed(root_exited, active) {
                return Ok(report);
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "Job Object after {budget:?}: active processes={active}, root exited={root_exited}"
                    ),
                ));
            }
            sleep_until(deadline);
        }
    }

    /// A duplicate of the recorded job handle.
    fn job_handle(&self) -> io::Result<OwnedHandle> {
        let guard = lock(&self.job);
        guard
            .as_ref()
            .ok_or_else(|| {
                io::Error::other("the supervised Job Object was never recorded; no spawn completed")
            })?
            .try_clone()
    }
}

/// Terminate every job process except the suspended root, then wait until the
/// job's process list names none of them.
fn wait_for_descendants(
    job: &OwnedHandle,
    root: ProcessId,
    budget: Duration,
    deadline: Instant,
) -> io::Result<()> {
    loop {
        ensure_time_remaining(budget, deadline)?;
        let descendants: Vec<ProcessId> = job_process_ids(job)?
            .into_iter()
            .filter(|process_id| *process_id != root)
            .collect();
        if descendants.is_empty() {
            return Ok(());
        }
        let listed = descendants.len();
        for process_id in descendants {
            ensure_time_remaining(budget, deadline)?;
            terminate_and_wait_process(job, process_id, deadline)?;
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    concat!(
                        "the supervised root {root} remains suspended with its lease; ",
                        "{listed} descendant processes were still listed after {budget:?}",
                    ),
                    root = root.raw(),
                    listed = listed,
                    budget = budget,
                ),
            ));
        }
        sleep_until(deadline);
    }
}

/// Observe the retained root handle's exit status once it has signalled.
///
/// The status is read from the process handle retained at spawn rather than
/// from a caller-supplied `ChildWrapper`, so a wrapper registered before tree
/// ownership cannot fabricate an exit status and make polling terminate the
/// Job Object while the real root is still alive. `GetExitCodeProcess` is only
/// read after [`observe_root_exit`] confirms the process object has exited, so
/// `STILL_ACTIVE` is never mistaken for a final status.
#[expect(
    unsafe_code,
    reason = "GetExitCodeProcess writes the exit code through an output pointer"
)]
pub(super) fn observe_root_status(process: &OwnedHandle) -> io::Result<Option<ExitStatus>> {
    if !observe_root_exit(process)? {
        return Ok(None);
    }
    let mut status = 0;
    // SAFETY: the retained handle stays live for the duration of the query and
    // the output pointer refers to writable storage.
    unsafe { GetExitCodeProcess(as_handle(process), &raw mut status) }
        .map_err(|error| windows_api_error(&error))?;
    Ok(Some(ExitStatus::from_raw(status)))
}

/// Whether the retained root process handle has signalled.
///
/// A zero-timeout wait reports `WAIT_OBJECT_0` once the process object has
/// exited and `WAIT_TIMEOUT` while it is still running. Any other result is a
/// failed observation and is never treated as exit.
#[expect(
    unsafe_code,
    reason = "WaitForSingleObject borrows the retained root process handle"
)]
pub(super) fn observe_root_exit(process: &OwnedHandle) -> io::Result<bool> {
    // SAFETY: the retained handle stays live for the duration of the wait.
    let state = unsafe { WaitForSingleObject(as_handle(process), 0) };
    if state == WAIT_OBJECT_0 {
        Ok(true)
    } else if state == WAIT_TIMEOUT {
        Ok(false)
    } else {
        Err(io::Error::other(format!(
            "observing the root process failed: {state:?}"
        )))
    }
}

/// Refuse another termination step once the teardown budget has expired.
fn ensure_time_remaining(budget: Duration, deadline: Instant) -> io::Result<()> {
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("the teardown budget of {budget:?} expired before the job was terminated"),
        ));
    }
    Ok(())
}

/// Lock shared supervisor state, recovering from a poisoned mutex.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Sleep for one poll interval without overrunning `deadline`.
fn sleep_until(deadline: Instant) {
    let remaining = deadline.saturating_duration_since(Instant::now());
    std::thread::sleep(POLL_INTERVAL.min(remaining));
}

#[cfg(test)]
#[path = "tree_windows_tests.rs"]
mod tests;
