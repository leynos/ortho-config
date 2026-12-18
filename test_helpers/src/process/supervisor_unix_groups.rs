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

use super::exit::sleep_until;
use super::scan::{self, GroupId, ProcessId};

/// Send `SIGSTOP` to the supervisor's group.
pub(super) fn freeze(group: Pid) -> io::Result<()> {
    signal_group_with(group, Signal::SIGSTOP)
}

/// The boundary one supervisor teardown scans.
#[derive(Debug, Clone, Copy)]
pub(super) enum TreeScope {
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
    /// Wrap one root and its scan boundary.
    pub(super) const fn new(root: ProcessId, scope: TreeScope) -> Self {
        Self { root, scope }
    }

    /// The supervisor's own group, which is frozen separately from nested
    /// groups and must also have no running member before teardown proceeds.
    const fn supervisor_group(&self) -> Pid {
        match self.scope {
            TreeScope::Descendants {
                supervisor_group, ..
            }
            | TreeScope::Session {
                supervisor_group, ..
            } => supervisor_group,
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
    let frozen = freeze_groups_until_stable(
        deadline,
        |limit| tree.descendant_groups(limit),
        freeze_group_number,
        |frozen, limit| is_frozen_stable(tree, frozen, limit),
    )?;
    Ok(frozen.into_iter().collect())
}

/// Repeat a scan until the observed groups add nothing and the set is stable.
///
/// The scan, freeze, and stability steps are injected so the fixed-point
/// behaviour can be tested without signalling real process groups. The
/// deadline is checked on entry, again after each scan, and before every
/// freeze signal, so a scan or signal that consumes the remaining budget
/// cannot start further work.
fn freeze_groups_until_stable(
    deadline: Instant,
    mut scan: impl FnMut(Instant) -> io::Result<Vec<u32>>,
    mut freeze: impl FnMut(u32) -> io::Result<()>,
    mut stable: impl FnMut(&BTreeSet<u32>, Instant) -> io::Result<bool>,
) -> io::Result<BTreeSet<u32>> {
    let mut frozen = BTreeSet::new();
    loop {
        scan::ensure_time_remaining(deadline, "freezing the supervised tree")
            .map_err(|error| with_identified_groups(error, &frozen))?;
        let observed = scan(deadline).map_err(|error| with_identified_groups(error, &frozen))?;
        scan::ensure_time_remaining(deadline, "freezing the supervised tree")
            .map_err(|error| with_identified_groups(error, &frozen))?;
        freeze_new_groups(&mut frozen, observed, deadline, &mut freeze)
            .map_err(|error| with_identified_groups(error, &frozen))?;
        if stable(&frozen, deadline).map_err(|error| with_identified_groups(error, &frozen))? {
            return Ok(frozen);
        }
        if Instant::now() >= deadline {
            return Err(with_identified_groups(freeze_timeout(), &frozen));
        }
        sleep_until(deadline);
    }
}

/// Freeze and record every observed group not already in `frozen`.
///
/// The deadline is checked before each signal so an earlier signal or scan
/// cannot let a later freeze start after the budget is spent.
fn freeze_new_groups(
    frozen: &mut BTreeSet<u32>,
    observed: Vec<u32>,
    deadline: Instant,
    freeze: &mut impl FnMut(u32) -> io::Result<()>,
) -> io::Result<()> {
    let new_groups: Vec<u32> = observed
        .into_iter()
        .filter(|group| !frozen.contains(group))
        .collect();
    for group in new_groups {
        scan::ensure_time_remaining(deadline, "freezing the supervised tree")?;
        freeze(group)?;
        frozen.insert(group);
    }
    Ok(())
}

/// Whether the frozen set is complete and every recorded member has stopped.
///
/// The supervisor's own group is checked alongside the nested groups: a
/// member forked before the group's `SIGSTOP` reached its parent stays
/// running, can call `setpgid` after the nested scan, and would otherwise
/// escape the supervisor-group kill. A running member is stopped again before
/// the next pass, and only a pass with no running member anywhere can be
/// stable.
fn is_frozen_stable(
    tree: &TreeScan,
    frozen: &BTreeSet<u32>,
    deadline: Instant,
) -> io::Result<bool> {
    let supervisor_number = group_number(tree.supervisor_group());
    let mut recorded: Vec<u32> = frozen.iter().copied().collect();
    recorded.push(supervisor_number);
    let running = scan::groups_with_running_members(&recorded, deadline)?;
    if !running.is_empty() {
        for group in &running {
            scan::ensure_time_remaining(deadline, "freezing the supervised tree")?;
            freeze_group_number(*group)?;
        }
        return Ok(false);
    }
    // Every recorded member is stopped or dead, so it cannot create a child
    // while this final scan runs. A group it created before it stopped is
    // still visible here and is frozen by the next pass.
    let observed = tree.descendant_groups(deadline)?;
    Ok(stable_after(frozen, &running, &observed))
}

/// Whether a scan taken from the recorded state proves the freeze is stable.
///
/// Stable means no recorded member can still run and the final scan reported
/// no group outside the frozen set.
fn stable_after(frozen: &BTreeSet<u32>, running: &[u32], observed: &[u32]) -> bool {
    running.is_empty() && observed.iter().all(|group| frozen.contains(group))
}

/// Preserve the groups identified so far in a freeze failure.
///
/// A failed freeze leaves the supervisor stopped and holding its lease. The
/// caller needs the recorded group identifiers to finish the recovery, so the
/// diagnostic carries them rather than discarding the evidence.
fn with_identified_groups(error: io::Error, frozen: &BTreeSet<u32>) -> io::Error {
    if frozen.is_empty() {
        return error;
    }
    io::Error::new(
        error.kind(),
        format!("{error}; identified groups: {frozen:?}"),
    )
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

/// Send `SIGKILL` to every recorded nested group while the budget remains.
///
/// A group that is not reached before the deadline is left stopped and is
/// reported by the survivor check instead. That keeps every phase of the
/// teardown inside the caller's budget.
pub(super) fn signal_groups(groups: &[u32], deadline: Instant) {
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
fn wait_for_members(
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
pub(super) fn group_number(group: Pid) -> u32 {
    u32::try_from(group.as_raw()).unwrap_or(0)
}

#[cfg(test)]
#[path = "supervisor_unix_groups_tests.rs"]
mod tests;
