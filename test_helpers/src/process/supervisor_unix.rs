//! Confirmed termination of a supervised Unix process tree.
//!
//! The runner gives every child its own process group, so a deadline kill
//! reaches exactly the tree that runner started. The same ownership means a
//! supervisor's group is not the group of a nested build it started: the
//! nested runner gives that build another group. Killing the supervisor alone
//! therefore leaves the build running, and any lease the build inherited is
//! released as soon as the supervisor's own handle closes.
//!
//! Teardown supplies the missing half. It freezes the supervisor's group with
//! `SIGSTOP`, records every distinct process group beneath it through parent
//! links, kills those nested groups before the supervisor's group, reaps the
//! root, and then polls the recorded groups until no live member remains.
//! Freezing first closes the window in which the supervisor could start
//! another descendant during enumeration.
//!
//! The entry-point wrapper keeps its existing single-group kill for the
//! runner's deadline path. This operation is only for teardown of a supervisor
//! whose nested groups would otherwise escape.

use nix::errno::Errno;
use nix::sys::signal::{Signal, killpg};
use nix::unistd::{Pid, getpgrp};
use std::fmt;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[path = "supervisor_unix_scan.rs"]
mod scan;

/// How often a teardown re-checks a recorded group.
const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// The groups signalled by one supervisor-tree teardown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TreeTermination {
    /// Every group sent `SIGKILL`, with the supervisor's group last.
    signalled_groups: Vec<u32>,
    /// Recorded groups that still had a live member when the budget expired.
    survivors: Vec<u32>,
}

impl TreeTermination {
    /// The groups sent `SIGKILL`, with the supervisor's group last.
    #[must_use]
    pub fn signalled_groups(&self) -> &[u32] {
        &self.signalled_groups
    }

    /// The groups that still had a live member when the budget expired.
    #[must_use]
    pub fn survivors(&self) -> &[u32] {
        &self.survivors
    }
}

impl fmt::Display for TreeTermination {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "terminated process groups {:?}; {} survivors",
            self.signalled_groups,
            self.survivors.len(),
        )
    }
}

/// A handle that terminates the whole tree of one spawned command.
///
/// [`configure`](super::configure) returns this value before the command is
/// spawned; the group leader's identifier is recorded during the spawn.
#[derive(Debug, Clone, Default)]
pub struct Supervisor {
    /// The root process ID, recorded once the wrapper has spawned it.
    root: Arc<Mutex<Option<u32>>>,
}

impl Supervisor {
    /// Create a supervisor that has not observed a root yet.
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// Record the spawned group leader.
    pub(super) fn record_root(&self, root: u32) {
        *lock(&self.root) = Some(root);
    }

    /// Freeze the supervisor, kill every distinct nested group it leads, then
    /// kill the supervisor's own group and confirm that the recorded groups
    /// are empty.
    ///
    /// The root must not have been reaped: once it is, its process-group
    /// identifier may be reused by an unrelated group. A root that exited but
    /// is still unreaped also defeats enumeration, because its children were
    /// re-parented when it exited; that state is reported rather than treated
    /// as a clean teardown.
    ///
    /// Confirmation covers only the groups enumerated here. A nested runner
    /// that the freeze does not cover can start a new process group between
    /// enumeration and the kills; that group is not recorded, so it is not
    /// part of the confirmation. ADR-0031 records the window, and the
    /// inherited lease still protects the target it writes to.
    ///
    /// # Errors
    ///
    /// Returns an error when the root was already reaped, the process table
    /// cannot be read, the root cannot be reaped within `budget`, a recorded
    /// group still has a live member when `budget` expires, or non-reaping
    /// root observation is unavailable on this target.
    pub fn terminate(
        &self,
        child: &mut dyn process_wrap::std::ChildWrapper,
        budget: Duration,
    ) -> io::Result<TreeTermination> {
        let root = self.root()?;
        let deadline = Instant::now().checked_add(budget).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "teardown budget is out of range",
            )
        })?;
        // Check ownership before any group lookup: a reaped root's identifier
        // may already name an unrelated group, so `getpgid` would be unsafe to
        // trust and any later signal could reach the wrong process.
        if root_exited(root)? {
            let supervisor_group = supervisor_group(root)?;
            ensure_signalable(supervisor_group)?;
            terminate_exited_root(child, supervisor_group, deadline)?;
            return Err(exited_before_enumeration());
        }
        let supervisor_group = supervisor_group(root)?;
        ensure_signalable(supervisor_group)?;
        freeze(supervisor_group)?;
        // Confirm the stop before enumerating. `SIGSTOP` delivery is
        // asynchronous, and a root that exits in the meantime has already
        // re-parented its children, so a scan from the root would find
        // nothing and report a clean teardown it did not achieve.
        or_abort_frozen(
            child,
            supervisor_group,
            deadline,
            confirm_stopped(root, deadline),
        )?;
        let caller_group = getpgrp().as_raw();
        let nested_groups = or_abort_frozen(
            child,
            supervisor_group,
            deadline,
            scan::descendant_groups(root, supervisor_group, caller_group, deadline),
        )?;
        signal_groups(&nested_groups);
        // Confirm the nested groups are empty while the supervisor still
        // holds its own lease handle. Killing the supervisor group first
        // would release that handle while a signalled writer could still be
        // exiting.
        let nested_survivors = or_abort_frozen(
            child,
            supervisor_group,
            deadline,
            wait_for_groups(&nested_groups, deadline),
        )?;
        if !nested_survivors.is_empty() {
            abort_frozen_root(child, supervisor_group, deadline);
            return Err(survivor_error(
                budget,
                "nested process groups",
                &nested_survivors,
            ));
        }
        signal_group(supervisor_group);
        // Confirm the supervisor group while the unreaped root still reserves
        // its identifier. Reaping first would let the identifier be reused,
        // and a later check could read an unrelated group.
        if let Err(error) = confirm_supervisor_group(supervisor_group, budget, deadline) {
            let _reap_result = reap_root(child, deadline);
            return Err(error);
        }
        reap_root(child, deadline)?;
        let mut signalled_groups = nested_groups;
        signalled_groups.push(group_number(supervisor_group));
        Ok(TreeTermination {
            signalled_groups,
            survivors: Vec::new(),
        })
    }

    /// The recorded root, or an error when no spawn was observed.
    fn root(&self) -> io::Result<u32> {
        lock(&self.root).ok_or_else(|| {
            io::Error::other("the supervised root was never recorded; no spawn completed")
        })
    }
}

/// Lock shared supervisor state, recovering from a poisoned mutex.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Convert a process identifier to the numeric group form reported to callers.
fn group_number(group: Pid) -> u32 {
    u32::try_from(group.as_raw()).unwrap_or(0)
}

/// The process group the recorded root leads.
fn supervisor_group(root: u32) -> io::Result<Pid> {
    let raw = i32::try_from(root)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid supervised root"))?;
    let pid = Pid::from_raw(raw);
    match nix::unistd::getpgid(Some(pid)) {
        Ok(group) => Ok(group),
        Err(Errno::ESRCH) => Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("the supervised process {root} no longer exists"),
        )),
        Err(error) => Err(io::Error::from(error)),
    }
}

/// Refuse groups that are reserved or belong to the calling process.
fn ensure_signalable(group: Pid) -> io::Result<()> {
    let caller_group = getpgrp();
    if group.as_raw() <= 1 || group == caller_group {
        return Err(io::Error::other(format!(
            "refusing to signal process group {}: it is reserved or belongs to the caller",
            group.as_raw(),
        )));
    }
    Ok(())
}

/// Whether the root exited but has not been reaped.
///
/// A reaped root is refused: its identifier may name another group now.
fn root_exited(root: u32) -> io::Result<bool> {
    let raw = i32::try_from(root)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid supervised root"))?;
    match super::root_exit_is_waitable(Pid::from_raw(raw)) {
        Ok(exited) => Ok(exited),
        Err(error) if error.raw_os_error() == Some(Errno::ECHILD as i32) => Err(io::Error::other(
            format!("refusing to tear down process {root} after its root was reaped"),
        )),
        Err(error) => Err(error),
    }
}

/// Stop the supervisor's group so it cannot start another descendant.
fn freeze(group: Pid) -> io::Result<()> {
    signal_group_with(group, Signal::SIGSTOP)
}

/// Best-effort termination when the supervisor exited before enumeration.
fn terminate_exited_root(
    child: &mut dyn process_wrap::std::ChildWrapper,
    supervisor_group: Pid,
    deadline: Instant,
) -> io::Result<()> {
    signal_group(supervisor_group);
    reap_root(child, deadline)
}

/// Send `signal` to one group, treating an already-absent group as success.
fn signal_group_with(group: Pid, signal: Signal) -> io::Result<()> {
    match killpg(group, signal) {
        Ok(()) | Err(Errno::ESRCH) => Ok(()),
        Err(error) => Err(io::Error::from(error)),
    }
}

/// Send `SIGKILL` to one group, treating an already-absent group as success.
fn signal_group(group: Pid) {
    let _ignored = signal_group_with(group, Signal::SIGKILL);
}

/// Send `SIGKILL` to every recorded nested group.
fn signal_groups(groups: &[u32]) {
    for group in groups {
        if let Ok(raw) = i32::try_from(*group) {
            signal_group(Pid::from_raw(raw));
        }
    }
}

/// The diagnostic for a root that exited before enumeration.
const EXITED_BEFORE_ENUMERATION: &str =
    "the supervised process exited before its descendant groups could be enumerated";

/// An error recording that a root exited before enumeration.
fn exited_before_enumeration() -> io::Error {
    io::Error::other(EXITED_BEFORE_ENUMERATION)
}

/// Confirm the freeze took effect on the root before enumeration.
fn confirm_stopped(root: u32, deadline: Instant) -> io::Result<()> {
    match scan::await_stopped(root, deadline)? {
        scan::RootState::Stopped => Ok(()),
        scan::RootState::Exited => Err(exited_before_enumeration()),
    }
}

/// Run one fallible teardown step, aborting the frozen root if it fails.
///
/// An enumeration, stop-confirmation, or group-wait failure must not leave
/// the frozen supervisor alive; the abort kills its group and reaps it while
/// the original error stays primary.
fn or_abort_frozen<T>(
    child: &mut dyn process_wrap::std::ChildWrapper,
    supervisor_group: Pid,
    deadline: Instant,
    step: io::Result<T>,
) -> io::Result<T> {
    match step {
        Ok(value) => Ok(value),
        Err(error) => {
            abort_frozen_root(child, supervisor_group, deadline);
            Err(error)
        }
    }
}

/// Kill a frozen root's group and reap it after a teardown failure.
fn abort_frozen_root(
    child: &mut dyn process_wrap::std::ChildWrapper,
    supervisor_group: Pid,
    deadline: Instant,
) {
    signal_group(supervisor_group);
    let _reap_result = reap_root(child, deadline);
}

/// The timeout diagnostic for groups that still had live members.
fn survivor_error(budget: Duration, scope: &str, survivors: &[u32]) -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        format!("{scope} still had live members after {budget:?}: {survivors:?}"),
    )
}

/// Confirm the supervisor group has no live member before its root is reaped.
///
/// The unreaped root reserves the group identifier, so this check cannot read
/// an unrelated group that reused it.
fn confirm_supervisor_group(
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

/// Reap the root, giving up at `deadline`.
fn reap_root(child: &mut dyn process_wrap::std::ChildWrapper, deadline: Instant) -> io::Result<()> {
    loop {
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

/// Poll the recorded groups until none has a live member or the budget ends.
fn wait_for_groups(groups: &[u32], deadline: Instant) -> io::Result<Vec<u32>> {
    loop {
        let survivors = scan::groups_with_live_members(groups, deadline)?;
        if survivors.is_empty() || Instant::now() >= deadline {
            return Ok(survivors);
        }
        sleep_until(deadline);
    }
}

/// Sleep for one poll interval without overrunning `deadline`.
fn sleep_until(deadline: Instant) {
    let remaining = deadline.saturating_duration_since(Instant::now());
    std::thread::sleep(POLL_INTERVAL.min(remaining));
}

#[cfg(test)]
#[path = "supervisor_unix_tests.rs"]
mod tests;
