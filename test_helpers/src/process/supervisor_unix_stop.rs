//! Bounded waiting for the supervised root to stop before enumeration.

use super::super::exit::sleep_until;
use super::{ProcessId, process_state};
use std::io;
use std::time::Instant;

/// What the freeze step observed about the supervised root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootState {
    /// `SIGSTOP` was delivered; the root can no longer start descendants.
    Stopped,
    /// The root exited before the stop took effect; its children are gone from
    /// the parent links that enumeration depends on.
    Exited,
}

/// Wait until `SIGSTOP` has taken effect on `root`, or report its exit.
///
/// Confirming the stop closes the window in which the root could exit between
/// the pre-check and enumeration: once the root is stopped, its children keep
/// their parent links until the teardown kills them.
pub fn await_stopped(root: ProcessId, deadline: Instant) -> io::Result<RootState> {
    loop {
        match process_state(root, deadline)? {
            Some(state) if state.is_stopped() => return Ok(RootState::Stopped),
            Some(state) if state.is_dead() => return Ok(RootState::Exited),
            None => return Ok(RootState::Exited),
            Some(_) => {}
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the supervised root did not stop before the teardown budget expired",
            ));
        }
        sleep_until(deadline);
    }
}
