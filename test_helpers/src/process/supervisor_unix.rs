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
//! `SIGSTOP`, repeatedly scans the tree's boundary and freezes every newly
//! discovered group, then kills the nested groups before the supervisor's
//! group and confirms that no recorded group has a live member. A
//! session-isolated supervisor is bounded by its dedicated session, so a
//! writer re-parented after its own parent exits is still reachable; a
//! parent-link supervisor is bounded by the root's descendants. Enumeration
//! ends only after a scan taken when every recorded member is stopped adds no
//! new group, so no running member can create a new group that the next scan
//! misses before stability. Without a ptrace-style freeze a member forked
//! during the first `SIGSTOP` can still call `setpgid` after the final scan
//! and leave the recorded set; re-freezing running supervisor-group members
//! before stability narrows that window but does not eliminate it. The
//! session boundary covers a `setpgid` that stays within the session, and the
//! inherited lease protects the target only while its holder remains. ADR-0037
//! records that remaining race.
//!
//! A supervisor left stopped by a failed teardown keeps its inherited lease.
//! That is deliberate: a replacement cannot acquire the target while an
//! unconfirmed descendant might still be writing. The caller must terminate
//! the frozen root once the failure has been recorded.
//!
//! The entry-point wrapper keeps its existing single-group kill for the
//! runner's deadline path. This operation is only for teardown of a supervisor
//! whose nested groups would otherwise escape.

use nix::errno::Errno;
use nix::unistd::{Pid, getpgrp};
use std::fmt;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[path = "supervisor_unix_exit.rs"]
mod exit;
#[path = "supervisor_unix_groups.rs"]
mod groups;
#[path = "supervisor_unix_scan.rs"]
mod scan;

use exit::{confirm_stopped, exited_before_enumeration, reap_root, terminate_exited_root};
use groups::{
    TreeScan, TreeScope, confirm_supervisor_group, freeze, freeze_descendant_groups, group_number,
    signal_group, signal_groups, survivor_error, wait_for_groups,
};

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
    /// Whether the root leads a dedicated session that bounds its tree.
    isolated_session: bool,
    /// Suppresses the nested kill so a regression can observe a survivor.
    #[cfg(test)]
    suppress_nested_kill: bool,
}

impl Supervisor {
    /// Create a supervisor for a root that shares the caller's session.
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// Create a supervisor for a root that leads its own session.
    pub(super) fn new_session() -> Self {
        Self {
            isolated_session: true,
            ..Self::new()
        }
    }

    /// Leave the nested groups unsignalled so a regression can observe one
    /// surviving the confirmation step.
    #[cfg(test)]
    pub(super) const fn suppress_nested_kill(&mut self) {
        self.suppress_nested_kill = true;
    }

    /// Record the spawned group leader.
    pub(super) fn record_root(&self, root: u32) {
        *lock(&self.root) = Some(root);
    }

    /// Whether a spawn has already recorded this supervisor's root.
    pub(super) fn has_root(&self) -> bool {
        lock(&self.root).is_some()
    }

    /// Freeze the supervisor and its nested groups, kill every recorded
    /// nested group, then kill the supervisor's own group and confirm that
    /// the recorded groups are empty.
    ///
    /// The root must not have been reaped: its group identifier may then name
    /// an unrelated group. A root that exited but is unreaped has already
    /// re-parented its children, so that state is reported rather than treated
    /// as clean.
    ///
    /// A failure after the freeze leaves the supervisor stopped rather than
    /// killing it. The stopped supervisor still holds its inherited lease, so
    /// no replacement can acquire the target while an unconfirmed descendant
    /// might be writing. The caller must terminate the frozen root explicitly.
    ///
    /// When the supervisor was configured for session isolation, the scan is
    /// bounded by the root's dedicated session, so a descendant that is
    /// re-parented after its own parent exits remains reachable. Without that
    /// isolation the scan follows parent links, and such an orphan is outside
    /// the boundary. A descendant that calls `setsid` leaves either boundary;
    /// ADR-0037 records that limit.
    ///
    /// # Errors
    ///
    /// Returns an error when the root was reaped, the process table cannot be
    /// read, the root cannot be reaped within `budget`, a recorded group
    /// survives the budget, or non-reaping observation is unavailable.
    pub fn terminate(
        &self,
        child: &mut dyn process_wrap::std::ChildWrapper,
        budget: Duration,
    ) -> io::Result<TreeTermination> {
        let root = self.root()?;
        // A reused configured command would have recorded a different root, and
        // every group lookup below would then act on the wrong tree. Refuse the
        // mismatch before any lookup or signal.
        let child_root = child.id();
        if child_root != root {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    concat!(
                        "the child process {child_root} does not match the ",
                        "supervised root {root}; create a new CommandWrap for each spawn",
                    ),
                    child_root = child_root,
                    root = root,
                ),
            ));
        }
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
        // From this point every failure returns with the supervisor stopped
        // (or at least still alive), keeping its lease held.
        freeze(supervisor_group)?;
        // Confirm the stop before enumerating. `SIGSTOP` delivery is
        // asynchronous, and a root that exits in the meantime has already
        // re-parented its children, so a scan from the root would find
        // nothing and report a clean teardown it did not achieve.
        confirm_stopped(root, deadline)?;
        let caller_group = scan::GroupId::new(getpgrp().as_raw());
        let tree = TreeScan::new(
            scan::ProcessId::new(root),
            self.scan_scope(root, supervisor_group, caller_group)?,
        );
        let nested_groups = freeze_descendant_groups(&tree, deadline)?;
        #[cfg(test)]
        let suppress = self.suppress_nested_kill;
        #[cfg(not(test))]
        let suppress = false;
        Self::kill_nested_groups(suppress, &nested_groups, deadline);
        // Confirm the nested groups are empty while the supervisor still
        // holds its own lease handle. Killing the supervisor group first
        // would release that handle while a signalled writer could still be
        // exiting. A survivor leaves the supervisor frozen so the lease stays
        // held; the caller reports the unconfirmed teardown.
        let nested_survivors = wait_for_groups(&nested_groups, deadline)?;
        if !nested_survivors.is_empty() {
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

    /// The scan boundary for a frozen root.
    ///
    /// A session-isolated supervisor must actually lead a session other than
    /// the caller's; a parent-link supervisor scans the root's descendants.
    fn scan_scope(
        &self,
        root: u32,
        supervisor_group: Pid,
        caller_group: scan::GroupId,
    ) -> io::Result<TreeScope> {
        if !self.isolated_session {
            return Ok(TreeScope::Descendants {
                supervisor_group,
                caller_group,
            });
        }
        let session = root_session(root)?;
        let caller_session = nix::unistd::getsid(None).map_err(io::Error::from)?;
        if session == caller_session.as_raw() {
            return Err(io::Error::other(concat!(
                "refusing to scan the caller's own session; ",
                "the supervisor is not a session leader",
            )));
        }
        Ok(TreeScope::Session {
            session,
            supervisor_group,
            caller_group,
        })
    }

    /// Signal every frozen nested group unless `suppress` is set.
    ///
    /// A regression suppresses this call to prove the survivor confirmation
    /// rejects an unsignalled group without killing the supervisor.
    fn kill_nested_groups(suppress: bool, nested_groups: &[u32], deadline: Instant) {
        if suppress {
            return;
        }
        signal_groups(nested_groups, deadline);
    }

    /// The recorded root, or an error when no spawn was observed.
    fn root(&self) -> io::Result<u32> {
        lock(&self.root).ok_or_else(|| {
            io::Error::other("the supervised root was never recorded; no spawn completed")
        })
    }
}

/// Whether one Linux process row is a live writer in `group`.
///
/// The row is folded with its thread group first, so a zombie leader whose
/// sibling thread still runs is a writer while a plain zombie is not.
#[cfg(target_os = "linux")]
pub(super) fn linux_entry_is_writer(
    proc_directory: &cap_std::fs_utf8::Dir,
    process_id: u32,
    group: i32,
    deadline: Instant,
) -> io::Result<bool> {
    let Some((state, _parent, process_group, _session)) =
        scan::linux_process_fields(proc_directory, process_id, deadline)?
    else {
        return Ok(false);
    };
    Ok(process_group == group && state.is_live())
}

/// Lock shared supervisor state, recovering from a poisoned mutex.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Look up a property of the recorded root, reporting a vanished root as
/// `NotFound`.
fn root_lookup<T>(root: u32, lookup: impl FnOnce(Pid) -> nix::Result<T>) -> io::Result<T> {
    let raw = i32::try_from(root)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "invalid supervised root"))?;
    match lookup(Pid::from_raw(raw)) {
        Ok(value) => Ok(value),
        Err(Errno::ESRCH) => Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("the supervised process {root} no longer exists"),
        )),
        Err(error) => Err(io::Error::from(error)),
    }
}

/// The session the recorded root leads.
fn root_session(root: u32) -> io::Result<i32> {
    root_lookup(root, |pid| nix::unistd::getsid(Some(pid))).map(nix::unistd::Pid::as_raw)
}

/// The process group the recorded root leads.
fn supervisor_group(root: u32) -> io::Result<Pid> {
    root_lookup(root, |pid| nix::unistd::getpgid(Some(pid)))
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

#[cfg(test)]
#[path = "supervisor_unix_tests.rs"]
mod tests;
