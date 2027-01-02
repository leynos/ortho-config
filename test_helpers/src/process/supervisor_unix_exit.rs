//! Reaping and exit diagnostics for supervisor-tree teardown.
//!
//! The supervisor reaps its root only after the recorded groups are confirmed
//! empty. These helpers keep the reaping bound, the exited-before-enumeration
//! diagnostic, and the freeze confirmation together so the main teardown flow
//! reads as the sequence of decisions it makes.

use super::groups::signal_group;
use super::scan;
use nix::unistd::Pid;
use std::io;
use std::time::{Duration, Instant};

/// How often a reap poll re-checks the root.
const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Best-effort termination when the supervisor exited before enumeration.
pub(super) fn terminate_exited_root(
    child: &mut dyn process_wrap::std::ChildWrapper,
    supervisor_group: Pid,
    deadline: Instant,
) -> io::Result<()> {
    signal_group(supervisor_group);
    reap_root(child, deadline)
}

/// The diagnostic for a root that exited before enumeration.
pub(super) const EXITED_BEFORE_ENUMERATION: &str =
    "the supervised process exited before its descendant groups could be enumerated";

/// An error recording that a root exited before enumeration.
pub(super) fn exited_before_enumeration() -> io::Error {
    io::Error::other(EXITED_BEFORE_ENUMERATION)
}

/// Confirm the freeze took effect on the root before enumeration.
pub(super) fn confirm_stopped(root: u32, deadline: Instant) -> io::Result<()> {
    match scan::await_stopped(scan::ProcessId::new(root), deadline)? {
        scan::RootState::Stopped => Ok(()),
        scan::RootState::Exited => Err(exited_before_enumeration()),
    }
}

/// Reap the root, giving up at `deadline`.
pub(super) fn reap_root(
    child: &mut dyn process_wrap::std::ChildWrapper,
    deadline: Instant,
) -> io::Result<()> {
    loop {
        // Teardown owns the tree now, so a writer scan must not hold a bound
        // left by an earlier operation poll.
        super::super::set_writer_scan_deadline(child, deadline);
        if child.try_wait()?.is_some() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the supervised root did not exit before the teardown budget expired",
            ));
        }
        sleep_until(deadline);
    }
}

/// Sleep for one poll interval without overrunning `deadline`.
pub(super) fn sleep_until(deadline: Instant) {
    let remaining = deadline.saturating_duration_since(Instant::now());
    std::thread::sleep(POLL_INTERVAL.min(remaining));
}
