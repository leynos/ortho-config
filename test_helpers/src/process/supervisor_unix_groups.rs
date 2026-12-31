//! Freezing and stabilising a supervised Unix tree's groups.
//!
//! Teardown freezes groups before it kills anything. A stopped process cannot
//! start another descendant, so repeated scans converge on a stable set: the
//! supervisor's group is stopped first, and every group a running descendant
//! creates is seen by the next scan and stopped in turn. Only a scan taken
//! after every recorded member is stopped can prove that no further group can
//! appear; the caller kills that stable set. Signalling and survivor polling
//! live in the `signals` submodule.

#[path = "supervisor_unix_signals.rs"]
mod signals;

use nix::unistd::Pid;
use std::collections::BTreeSet;
use std::io;
use std::time::Instant;

use super::exit::sleep_until;
use super::scan::{self, GroupId, ProcessId};
use signals::freeze_group_number;

pub(super) use signals::{
    confirm_supervisor_group, freeze, group_number, signal_group, signal_groups, survivor_error,
    wait_for_groups,
};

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

/// A monotonic clock used to judge teardown deadlines.
///
/// The production path reads the system clock. Tests inject a scripted clock
/// so budget exhaustion is deterministic and cannot depend on how promptly a
/// closure starts after a short deadline is set.
trait MonotonicClock {
    /// The current instant on this clock.
    fn now(&self) -> Instant;
}

/// The system's monotonic clock.
struct SystemClock;

impl MonotonicClock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// Refuse to start another step once the teardown budget has expired.
fn ensure_remaining(
    clock: &impl MonotonicClock,
    deadline: Instant,
    operation: &str,
) -> io::Result<()> {
    if clock.now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("{operation} exceeded the teardown budget"),
        ));
    }
    Ok(())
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
    let clock = SystemClock;
    let mut steps = FreezeSteps {
        clock: &clock,
        deadline,
        scan: |limit| tree.descendant_groups(limit),
        freeze: freeze_group_number,
        stable: |frozen: &BTreeSet<u32>, limit| is_frozen_stable(tree, frozen, limit),
    };
    let frozen = freeze_groups_until_stable(&mut steps)?;
    Ok(frozen.into_iter().collect())
}

/// Repeat a scan until the observed groups add nothing and the set is stable.
///
/// The scan, freeze, and stability steps are injected so the fixed-point
/// behaviour can be tested without signalling real process groups. The
/// deadline is checked on entry, again after each scan, before the stability
/// check, and again before accepting a stable result, so a scan, signal, or
/// stability pass that consumes the remaining budget cannot report success or
/// start further work.
/// The injected steps and clock for one freeze-to-stability run.
///
/// Grouping them keeps the driver's argument list small while letting tests
/// script the scan, freeze, and stability callbacks deterministically.
struct FreezeSteps<'a, C, Scan, Freeze, Stable> {
    /// The clock used to judge the deadline.
    clock: &'a C,
    /// The deadline for the whole freeze run.
    deadline: Instant,
    /// One scan of the observed groups.
    scan: Scan,
    /// The signal that freezes one group.
    freeze: Freeze,
    /// Whether the recorded set is stable.
    stable: Stable,
}

/// Repeat a scan until the observed groups add nothing and the set is stable.
///
/// The scan, freeze, and stability steps are injected so the fixed-point
/// behaviour can be tested without signalling real process groups. The
/// deadline is checked on entry, again after each scan, before the stability
/// check, and again before accepting a stable result, so a scan, signal, or
/// stability pass that consumes the remaining budget cannot report success or
/// start further work.
fn freeze_groups_until_stable<C, Scan, Freeze, Stable>(
    steps: &mut FreezeSteps<'_, C, Scan, Freeze, Stable>,
) -> io::Result<BTreeSet<u32>>
where
    C: MonotonicClock,
    Scan: FnMut(Instant) -> io::Result<Vec<u32>>,
    Freeze: FnMut(u32) -> io::Result<()>,
    Stable: FnMut(&BTreeSet<u32>, Instant) -> io::Result<bool>,
{
    let mut frozen = BTreeSet::new();
    loop {
        ensure_remaining(steps.clock, steps.deadline, "freezing the supervised tree")
            .map_err(|error| with_identified_groups(error, &frozen))?;
        let observed =
            (steps.scan)(steps.deadline).map_err(|error| with_identified_groups(error, &frozen))?;
        ensure_remaining(steps.clock, steps.deadline, "freezing the supervised tree")
            .map_err(|error| with_identified_groups(error, &frozen))?;
        freeze_new_groups(steps, &mut frozen, observed)
            .map_err(|error| with_identified_groups(error, &frozen))?;
        ensure_remaining(steps.clock, steps.deadline, "freezing the supervised tree")
            .map_err(|error| with_identified_groups(error, &frozen))?;
        let is_stable = (steps.stable)(&frozen, steps.deadline)
            .map_err(|error| with_identified_groups(error, &frozen))?;
        ensure_remaining(steps.clock, steps.deadline, "freezing the supervised tree")
            .map_err(|error| with_identified_groups(error, &frozen))?;
        if is_stable {
            return Ok(frozen);
        }
        if steps.clock.now() >= steps.deadline {
            return Err(with_identified_groups(freeze_timeout(), &frozen));
        }
        sleep_until(steps.deadline);
    }
}

/// Freeze and record every observed group not already in `frozen`.
///
/// The deadline is checked before each signal so an earlier signal or scan
/// cannot let a later freeze start after the budget is spent.
fn freeze_new_groups<C, Scan, Freeze, Stable>(
    steps: &mut FreezeSteps<'_, C, Scan, Freeze, Stable>,
    frozen: &mut BTreeSet<u32>,
    observed: Vec<u32>,
) -> io::Result<()>
where
    C: MonotonicClock,
    Scan: FnMut(Instant) -> io::Result<Vec<u32>>,
    Freeze: FnMut(u32) -> io::Result<()>,
    Stable: FnMut(&BTreeSet<u32>, Instant) -> io::Result<bool>,
{
    let new_groups: Vec<u32> = observed
        .into_iter()
        .filter(|group| !frozen.contains(group))
        .collect();
    for group in new_groups {
        ensure_remaining(steps.clock, steps.deadline, "freezing the supervised tree")?;
        (steps.freeze)(group)?;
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

#[cfg(test)]
#[path = "supervisor_unix_groups_tests.rs"]
mod tests;

#[cfg(all(test, unix))]
#[path = "supervisor_unix_groups_live_tests.rs"]
mod live_tests;
