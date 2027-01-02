//! Process-liveness and stopped-state probes for supervisor teardown tests.
//!
//! Linux reads `/proc/<pid>/stat`; other Unix targets ask `ps`. The state
//! classification is shared with the supervisor's scans. A zombie is not
//! live: it cannot write and cannot refuse a signal, so it does not count as
//! a survivor. Every wait here is bounded by its caller's deadline.

#[cfg(not(target_os = "linux"))]
use nix::errno::Errno;
#[cfg(not(target_os = "linux"))]
use nix::sys::signal::kill;
#[cfg(not(target_os = "linux"))]
use nix::unistd::Pid;
use process_wrap::std::ChildWrapper;
use std::time::{Duration, Instant};

use super::super::scan::{ProcessId, ProcessState, process_state};

/// How often a liveness wait re-checks its condition.
const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Whether `process_id` is a live, non-zombie process before `deadline`.
pub(super) fn process_is_active(process_id: ProcessId, deadline: Instant) -> std::io::Result<bool> {
    #[cfg(target_os = "linux")]
    {
        Ok(process_state_of(process_id, deadline)?.is_some_and(ProcessState::is_live))
    }
    #[cfg(not(target_os = "linux"))]
    {
        active_without_proc(process_id, deadline)
    }
}

/// Non-Linux liveness check: signal zero, then read the state for a zombie.
#[cfg(not(target_os = "linux"))]
fn active_without_proc(process_id: ProcessId, deadline: Instant) -> std::io::Result<bool> {
    let raw =
        i32::try_from(process_id.raw()).map_err(|_| std::io::Error::other("invalid process ID"))?;
    match kill(Pid::from_raw(raw), None) {
        // `EPERM` means the process exists but this caller may not signal it,
        // so it takes the same state check as a successful probe.
        Ok(()) | Err(Errno::EPERM) => {
            Ok(process_state_of(process_id, deadline)?.is_some_and(ProcessState::is_live))
        }
        Err(Errno::ESRCH) => Ok(false),
        Err(error) => Err(std::io::Error::from(error)),
    }
}

/// The state for `process_id`, when the platform can report it.
fn process_state_of(
    process_id: ProcessId,
    deadline: Instant,
) -> std::io::Result<Option<ProcessState>> {
    process_state(process_id, deadline)
}

/// Poll `condition` until it is true or `limit` elapses.
fn wait_until<Condition>(
    limit: Duration,
    timed_out: impl FnOnce() -> String,
    mut condition: Condition,
) -> std::io::Result<()>
where
    Condition: FnMut(Instant) -> std::io::Result<bool>,
{
    let deadline = Instant::now() + limit;
    loop {
        if condition(deadline)? {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                timed_out(),
            ));
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

/// The state a liveness wait is waiting for.
#[derive(Debug, Clone, Copy)]
enum StateWait {
    /// Wait for the process to stop.
    Stopped,
    /// Wait for the process to stop being live.
    Inactive,
}

impl StateWait {
    /// The phrase a timeout diagnostic uses for this wait.
    const fn description(self) -> &'static str {
        match self {
            Self::Stopped => "not stopped",
            Self::Inactive => "still active",
        }
    }

    /// Whether `state` satisfies this wait.
    fn matches(self, state: ProcessState) -> bool {
        match self {
            Self::Stopped => state.is_stopped(),
            Self::Inactive => !state.is_live(),
        }
    }

    /// Whether a vanished process satisfies this wait.
    const fn vanished_matches(self) -> bool {
        matches!(self, Self::Inactive)
    }
}

/// Wait until `process_id` satisfies `wait`, giving up at `limit`.
fn wait_for_state(process_id: ProcessId, limit: Duration, wait: StateWait) -> std::io::Result<()> {
    wait_until(
        limit,
        || {
            format!(
                "process {} was {} after {limit:?}",
                process_id.raw(),
                wait.description(),
            )
        },
        |deadline| {
            Ok(process_state_of(process_id, deadline)?
                .map_or_else(|| wait.vanished_matches(), |state| wait.matches(state)))
        },
    )
}

/// Wait until `process_id` is stopped, giving up at `limit`.
pub(super) fn wait_until_stopped(process_id: ProcessId, limit: Duration) -> std::io::Result<()> {
    wait_for_state(process_id, limit, StateWait::Stopped)
}

/// Wait until `process_id` is no longer live, giving up at `limit`.
pub(super) fn wait_until_inactive(process_id: ProcessId, limit: Duration) -> std::io::Result<()> {
    wait_for_state(process_id, limit, StateWait::Inactive)
}

/// Wait until the wrapper can reap `child`, giving up at `limit`.
pub(super) fn wait_for_status(
    child: &mut dyn ChildWrapper,
    limit: Duration,
) -> std::io::Result<()> {
    wait_until(
        limit,
        || "the supervised root was not reapable before the bound".to_owned(),
        |deadline| {
            super::super::super::set_writer_scan_deadline(child, deadline);
            Ok(child.try_wait()?.is_some())
        },
    )
}
