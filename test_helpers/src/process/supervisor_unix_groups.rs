//! Freezing, signalling, and confirming a supervised Unix tree's groups.
//!
//! Teardown freezes groups before it kills anything. A stopped process cannot
//! start another descendant, so repeated scans converge on a stable set: the
//! supervisor's group is stopped first, and every group a running descendant
//! creates is seen by the next scan and stopped in turn. Only a scan taken
//! after every recorded member is stopped can prove that no further group can
//! appear; the caller kills that stable set.

use nix::errno::Errno;
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use std::collections::BTreeSet;
use std::io;
use std::time::{Duration, Instant};

use super::scan::{self, GroupId, ProcessId};
use super::sleep_until;

/// Send `SIGSTOP` to the supervisor's group.
pub(super) fn freeze(group: Pid) -> io::Result<()> {
    signal_group_with(group, Signal::SIGSTOP)
}

/// The boundary one supervisor teardown scans.
#[derive(Debug, Clone, Copy)]
enum TreeScope {
    /// Parent links from the root; used when the root is not a session leader.
    Descendants {
        /// The supervisor's own group, excluded from nested results.
        supervisor_group: Pid,
        /// The caller's group, never signalled.
        caller_group: GroupId,
    },
    /// Every process in the root's dedicated session.
    Session {
        /// The session the root leads.
        session: i32,
        /// The supervisor's own group, excluded from nested results.
        supervisor_group: Pid,
        /// The caller's group, never signalled.
        caller_group: GroupId,
    },
}

/// The root and boundary one supervisor teardown scans.
pub(super) struct TreeScan {
    /// The unreaped supervisor root.
    root: ProcessId,
    /// How the supervised tree is bounded.
    scope: TreeScope,
}

impl TreeScan {
    /// Bound the tree by parent links from `root`.
    pub(super) const fn descendants(
        root: ProcessId,
        supervisor_group: Pid,
        caller_group: GroupId,
    ) -> Self {
        Self {
            root,
            scope: TreeScope::Descendants {
                supervisor_group,
                caller_group,
            },
        }
    }

    /// Bound the tree by the dedicated session `root` leads.
    pub(super) const fn session(
        root: ProcessId,
        session: i32,
        supervisor_group: Pid,
        caller_group: GroupId,
    ) -> Self {
        Self {
            root,
            scope: TreeScope::Session {
                session,
                supervisor_group,
                caller_group,
            },
        }
    }

    /// The distinct nested groups inside this scan's boundary.
    fn descendant_groups(&self, deadline: Instant) -> io::Result<Vec<u32>> {
        match self.scope {
            TreeScope::Descendants {
                supervisor_group,
                caller_group,
            } => scan::descendant_groups(self.root, supervisor_group, caller_group, deadline),
            TreeScope::Session {
                session,
                supervisor_group,
                caller_group,
            } => scan::session_groups(session, supervisor_group, caller_group, deadline),
        }
    }
}

/// Freeze every distinct nested group beneath the stopped supervisor.
///
/// The scan repeats until a pass adds no new group and every recorded group
/// has stopped. A final scan taken from that stable state cannot race with a
/// new spawn, so any group it still reports is frozen before the next pass.
///
/// # Errors
///
/// Returns an error when a scan cannot be read, a group cannot be stopped, or
/// the set has not stabilised within `deadline`.
pub(super) fn freeze_descendant_groups(tree: &TreeScan, deadline: Instant) -> io::Result<Vec<u32>> {
    let mut frozen = BTreeSet::new();
    loop {
        let observed = tree.descendant_groups(deadline)?;
        freeze_new_groups(&mut frozen, observed)?;
        if is_frozen_stable(tree, &frozen, deadline)? {
            return Ok(frozen.into_iter().collect());
        }
        if Instant::now() >= deadline {
            return Err(freeze_timeout());
        }
        sleep_until(deadline);
    }
}

/// Freeze and record every observed group not already in `frozen`.
fn freeze_new_groups(frozen: &mut BTreeSet<u32>, observed: Vec<u32>) -> io::Result<()> {
    let new_groups: Vec<u32> = observed
        .into_iter()
        .filter(|group| !frozen.contains(group))
        .collect();
    for group in new_groups {
        freeze_group_number(group)?;
        frozen.insert(group);
    }
    Ok(())
}

/// Whether the frozen set is complete and every recorded member has stopped.
fn is_frozen_stable(
    tree: &TreeScan,
    frozen: &BTreeSet<u32>,
    deadline: Instant,
) -> io::Result<bool> {
    let recorded: Vec<u32> = frozen.iter().copied().collect();
    if !scan::groups_with_running_members(&recorded, deadline)?.is_empty() {
        return Ok(false);
    }
    // Every recorded member is stopped or dead, so it cannot create a child
    // while this final scan runs. A group it created before it stopped is
    // still visible here and is frozen by the next pass.
    let stable = tree.descendant_groups(deadline)?;
    Ok(stable.iter().all(|group| frozen.contains(group)))
}

/// The timeout diagnostic for a descendant set that did not stabilise.
fn freeze_timeout() -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        concat!(
            "the supervisor's descendant groups did not stop ",
            "before the teardown budget expired",
        ),
    )
}

/// Send `SIGSTOP` to one nested group.
fn freeze_group_number(group: u32) -> io::Result<()> {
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
pub(super) fn signal_group(group: Pid) {
    let _ignored = signal_group_with(group, Signal::SIGKILL);
}

/// Send `SIGKILL` to every recorded nested group.
pub(super) fn signal_groups(groups: &[u32]) {
    for group in groups {
        if let Ok(raw) = i32::try_from(*group) {
            signal_group(Pid::from_raw(raw));
        }
    }
}

/// The timeout diagnostic for groups that still had live members.
pub(super) fn survivor_error(budget: Duration, scope: &str, survivors: &[u32]) -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        format!("{scope} still had live members after {budget:?}: {survivors:?}"),
    )
}

/// Confirm the supervisor group has no live member before its root is reaped.
///
/// The unreaped root reserves the group identifier, so this check cannot read
/// an unrelated group that reused it.
pub(super) fn confirm_supervisor_group(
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
pub(super) fn wait_for_groups(groups: &[u32], deadline: Instant) -> io::Result<Vec<u32>> {
    loop {
        let survivors = scan::groups_with_live_members(groups, deadline)?;
        if survivors.is_empty() || Instant::now() >= deadline {
            return Ok(survivors);
        }
        sleep_until(deadline);
    }
}

/// Convert a process identifier to the numeric group form reported to callers.
pub(super) fn group_number(group: Pid) -> u32 {
    u32::try_from(group.as_raw()).unwrap_or(0)
}
