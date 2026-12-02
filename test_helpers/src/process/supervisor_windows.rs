//! Confirmed termination of a supervised Windows Job Object tree.
//!
//! The wrapper's outer Job Object is created with
//! `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` and no breakaway limit. A nested job a
//! supervisor creates therefore remains in the hierarchy: Windows 8 and later
//! allow the assignment, and older hosts fail it closed. `TerminateJobObject`
//! on the outer job terminates every process in that hierarchy, and the
//! outer job's accounting aggregates each child job's processes, so the
//! active-process count is the confirmation that nothing survived.
//!
//! Completion ports are deliberately unused: their notifications are not
//! guaranteed, and polling the documented accounting is enough to confirm the
//! tree is empty.

use super::{active_processes, as_handle, windows_api_error};
use process_wrap::std::ChildWrapper;
use std::fmt;
use std::io;
use std::os::windows::io::OwnedHandle;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::System::JobObjects::TerminateJobObject;

/// How often a teardown re-checks the job's active-process count.
const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// The state confirmed by one supervisor-tree teardown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TreeTermination {
    /// The outer job's aggregated active-process count when confirmation ran.
    active_processes: u32,
}

impl TreeTermination {
    /// The outer job's aggregated active-process count at confirmation.
    ///
    /// Confirmed teardown always reports zero; the accessor exists so a
    /// regression can assert the count it actually observed.
    #[must_use]
    pub const fn active_processes(self) -> u32 {
        self.active_processes
    }
}

impl fmt::Display for TreeTermination {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "terminated the owned Job Object; {} active processes remained",
            self.active_processes,
        )
    }
}

/// A handle that terminates the whole tree of one spawned command.
///
/// [`configure`](super::configure) returns this value before the command is
/// spawned. It shares the single owned job handle with the command wrapper and
/// the child wrapper, so the job's kill-on-close backstop fires when all three
/// owners are dropped.
#[derive(Debug, Clone, Default)]
pub struct Supervisor {
    /// The outer job handle, shared with the child wrapper.
    job: Arc<Mutex<Option<OwnedHandle>>>,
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

    /// Terminate the owned job and confirm that its whole hierarchy is empty.
    ///
    /// `TerminateJobObject` already includes every child job in the
    /// hierarchy, so no separate walk is needed. The root is reaped while the
    /// count is polled, and confirmation fails rather than claiming success
    /// when the budget expires with processes still active.
    ///
    /// # Errors
    ///
    /// Returns an error when no job was recorded, the job cannot be
    /// terminated or queried, the root cannot be reaped, or the active-process
    /// count has not reached zero within `budget`.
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
        // SAFETY: the recorded handle names the private job that owns this
        // command's tree, and termination needs only that handle.
        unsafe { TerminateJobObject(as_handle(&job), 1) }
            .map_err(|error| windows_api_error(&error))?;
        loop {
            let _status = child.try_wait()?;
            let active = active_processes(&job)?;
            if active == 0 {
                return Ok(TreeTermination {
                    active_processes: 0,
                });
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "the owned Job Object still had {active} active processes after {budget:?}"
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
