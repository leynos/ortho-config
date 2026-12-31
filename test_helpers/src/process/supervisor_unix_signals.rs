//! Signalling and survivor confirmation for supervised Unix process groups.
//!
//! Freezing and killing are the only writes teardown makes to process groups.
//! Survivor confirmation polls the recorded groups until none has a live
//! member; if the budget expires before a final observation, the recorded
//! groups are returned conservatively so the caller cannot misreport them as
//! empty.

use nix::errno::Errno;
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use std::io;
use std::time::{Duration, Instant};

use super::super::exit::sleep_until;
use super::super::scan;

/// Send `SIGSTOP` to the supervisor's group.
pub(crate) fn freeze(group: Pid) -> io::Result<()> {
    signal_group_with(group, Signal::SIGSTOP)
}

/// Send `SIGSTOP` to one nested group.
pub(crate) fn freeze_group_number(group: u32) -> io::Result<()> {
    let raw = i32::try_from(group)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid nested group"))?;
    signal_group_with(Pid::from_raw(raw), Signal::SIGSTOP)
}

/// Send `signal` to one group, treating an already-absent group as success.
fn signal_group_with(group: Pid, signal: Signal) -> io::Result<()> {
    match killpg(group, signal) {
        Ok(()) | Err(Errno::ESRCH) => Ok(()),
        Err(error) => Err(io::Error::from(error)),
    }
}

/// Send `SIGKILL` to one group, treating an already-absent group as success.
pub(crate) fn signal_group(group: Pid) {
    let _ignored = signal_group_with(group, Signal::SIGKILL);
}

/// Send `SIGKILL` to every recorded nested group while the budget remains.
///
/// A group that is not reached before the deadline is left stopped and is
/// reported by the survivor check instead. That keeps every phase of the
/// teardown inside the caller's budget.
pub(crate) fn signal_groups(groups: &[u32], deadline: Instant) {
    for group in groups {
        if Instant::now() >= deadline {
            return;
        }
        if let Ok(raw) = i32::try_from(*group) {
            signal_group(Pid::from_raw(raw));
        }
    }
}

/// The timeout diagnostic for groups that still had live members.
pub(crate) fn survivor_error(budget: Duration, scope: &str, survivors: &[u32]) -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        format!("{scope} still had live members after {budget:?}: {survivors:?}"),
    )
}

/// Confirm the supervisor group has no live member before its root is reaped.
///
/// The unreaped root reserves the group identifier, so this check cannot read
/// an unrelated group that reused it.
pub(crate) fn confirm_supervisor_group(
    supervisor_group: Pid,
    budget: Duration,
    deadline: Instant,
) -> io::Result<()> {
    let survivors = wait_for_groups(&[group_number(supervisor_group)], deadline)?;
    if survivors.is_empty() {
        Ok(())
    } else {
        Err(survivor_error(
            budget,
            "the supervisor process group",
            &survivors,
        ))
    }
}

/// Poll the recorded groups until none has a live member or the budget ends.
pub(crate) fn wait_for_groups(groups: &[u32], deadline: Instant) -> io::Result<Vec<u32>> {
    match wait_for_members(deadline, |limit| {
        scan::groups_with_live_members(groups, limit)
    }) {
        Ok(survivors) => Ok(survivors),
        // If the budget expires before a final scan can run, the recorded
        // groups are the conservative survivor set: none of them may be
        // treated as confirmed empty without an observation.
        Err(error) if error.kind() == io::ErrorKind::TimedOut => Ok(groups.to_vec()),
        Err(error) => Err(error),
    }
}

/// Poll an injected survivor query until it reports none or the budget ends.
pub(crate) fn wait_for_members(
    deadline: Instant,
    mut survivors: impl FnMut(Instant) -> io::Result<Vec<u32>>,
) -> io::Result<Vec<u32>> {
    loop {
        let remaining = survivors(deadline)?;
        if remaining.is_empty() || Instant::now() >= deadline {
            return Ok(remaining);
        }
        sleep_until(deadline);
    }
}

/// Convert a process identifier to the numeric group form reported to callers.
pub(crate) fn group_number(group: Pid) -> u32 {
    u32::try_from(group.as_raw()).unwrap_or(0)
}
