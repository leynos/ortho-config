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

#[cfg(target_os = "linux")]
use cap_std::ambient_authority;
#[cfg(target_os = "linux")]
use cap_std::fs_utf8::Dir;
use nix::errno::Errno;
use nix::sys::signal::{Signal, killpg};
use nix::unistd::{Pid, getpgrp};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::io;
#[cfg(not(target_os = "linux"))]
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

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
    /// kill the supervisor's own group and confirm that nothing survives.
    ///
    /// The root must not have been reaped: once it is, its process-group
    /// identifier may be reused by an unrelated group. A root that exited but
    /// is still unreaped also defeats enumeration, because its children were
    /// re-parented when it exited; that state is reported rather than treated
    /// as a clean teardown.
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
            terminate_exited_root(child, supervisor_group, deadline)?;
            return Err(io::Error::other(
                "the supervised process exited before its descendant groups could be enumerated",
            ));
        }
        let supervisor_group = supervisor_group(root)?;
        ensure_signalable(supervisor_group)?;
        freeze(supervisor_group)?;
        let nested_groups = descendant_groups(root, supervisor_group)?;
        signal_groups(&nested_groups);
        signal_group(supervisor_group);
        reap_root(child, deadline)?;
        let survivors = wait_for_groups(&nested_groups, deadline)?;
        let mut signalled_groups = nested_groups;
        signalled_groups.push(group_number(supervisor_group));
        if !survivors.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "nested process groups still had live members after {budget:?}: {survivors:?}"
                ),
            ));
        }
        Ok(TreeTermination {
            signalled_groups,
            survivors,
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

/// The distinct nested process groups beneath `root`.
fn descendant_groups(root: u32, supervisor_group: Pid) -> io::Result<Vec<u32>> {
    let entries = process_snapshot()?;
    let groups_by_pid: HashMap<u32, i32> = entries
        .iter()
        .map(|entry| (entry.process_id, entry.group))
        .collect();
    let mut groups = BTreeSet::new();
    for process_id in descendants(&entries, root) {
        let Some(group) = groups_by_pid.get(&process_id).copied() else {
            continue;
        };
        // Group 0 and 1 are never signalled, and members of the supervisor's
        // own group die with it rather than with a nested-group kill.
        if group > 1
            && group != supervisor_group.as_raw()
            && let Ok(number) = u32::try_from(group)
        {
            groups.insert(number);
        }
    }
    Ok(groups.into_iter().collect())
}

/// Every process identifier reachable from `root` through parent links.
fn descendants(entries: &[ProcessEntry], root: u32) -> Vec<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for entry in entries {
        children
            .entry(entry.parent)
            .or_default()
            .push(entry.process_id);
    }
    let mut seen = HashSet::new();
    let mut frontier = vec![root];
    let mut found = Vec::new();
    while let Some(parent) = frontier.pop() {
        for child in children.get(&parent).into_iter().flatten().copied() {
            if seen.insert(child) {
                found.push(child);
                frontier.push(child);
            }
        }
    }
    found
}

/// One process-table row: identifier, parent, and process group.
#[derive(Debug, Clone, Copy)]
struct ProcessEntry {
    /// The process identifier.
    process_id: u32,
    /// The parent process identifier.
    parent: u32,
    /// The process-group identifier; kernel threads report zero.
    group: i32,
}

/// Read the process table while the supervisor is frozen.
#[cfg(target_os = "linux")]
fn process_snapshot() -> io::Result<Vec<ProcessEntry>> {
    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    let mut entries = Vec::new();
    for entry_result in proc_directory.read_dir(".")? {
        let entry = entry_result?;
        let Ok(process_id) = entry.file_name()?.parse::<u32>() else {
            continue;
        };
        let relative_stat = format!("{process_id}/stat");
        let Some(stat) =
            super::read_proc_stat(|| proc_directory.read_to_string(relative_stat.as_str()))?
        else {
            continue;
        };
        let (_, parent, group) = super::proc_stat_fields(&stat)?;
        entries.push(ProcessEntry {
            process_id,
            parent,
            group,
        });
    }
    Ok(entries)
}

/// Read the process table through `ps` on Unix targets without `/proc`.
#[cfg(not(target_os = "linux"))]
fn process_snapshot() -> io::Result<Vec<ProcessEntry>> {
    let table = run_ps(&["-A", "-o", "pid=,ppid=,pgid="])?;
    table
        .lines()
        .filter_map(parse_process_entry)
        .collect::<Vec<_>>()
        .into_iter()
        .map(Ok)
        .collect()
}

/// Parse one `pid ppid pgid` row.
#[cfg(not(target_os = "linux"))]
fn parse_process_entry(line: &str) -> Option<ProcessEntry> {
    let mut fields = line.split_whitespace();
    let process_id = fields.next()?.parse().ok()?;
    let parent = fields.next()?.parse().ok()?;
    let group = fields.next()?.parse().ok()?;
    Some(ProcessEntry {
        process_id,
        parent,
        group,
    })
}

/// Run `ps` with `arguments` and return its standard output.
#[cfg(not(target_os = "linux"))]
fn run_ps(arguments: &[&str]) -> io::Result<String> {
    let output = Command::new("ps").args(arguments).output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "reading the process table failed: {}",
            String::from_utf8_lossy(&output.stderr).trim(),
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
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
        let survivors = groups_with_live_members(groups)?;
        if survivors.is_empty() || Instant::now() >= deadline {
            return Ok(survivors);
        }
        sleep_until(deadline);
    }
}

/// The recorded groups that still have a live (non-zombie) member.
#[cfg(target_os = "linux")]
fn groups_with_live_members(groups: &[u32]) -> io::Result<Vec<u32>> {
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    let wanted: HashSet<i32> = groups
        .iter()
        .filter_map(|group| i32::try_from(*group).ok())
        .collect();
    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    let mut live = BTreeSet::new();
    for entry_result in proc_directory.read_dir(".")? {
        let entry = entry_result?;
        let Ok(process_id) = entry.file_name()?.parse::<u32>() else {
            continue;
        };
        let relative_stat = format!("{process_id}/stat");
        let Some(stat) =
            super::read_proc_stat(|| proc_directory.read_to_string(relative_stat.as_str()))?
        else {
            continue;
        };
        let (state, _, group) = super::proc_stat_fields(&stat)?;
        if wanted.contains(&group)
            && !matches!(state, 'Z' | 'X')
            && let Ok(number) = u32::try_from(group)
        {
            live.insert(number);
        }
    }
    Ok(live.into_iter().collect())
}

/// The recorded groups that still have a live (non-zombie) member.
#[cfg(not(target_os = "linux"))]
fn groups_with_live_members(groups: &[u32]) -> io::Result<Vec<u32>> {
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    let wanted: HashSet<i32> = groups
        .iter()
        .filter_map(|group| i32::try_from(*group).ok())
        .collect();
    let table = run_ps(&["-A", "-o", "pgid=,stat="])?;
    let mut live = BTreeSet::new();
    for line in table.lines() {
        let mut fields = line.split_whitespace();
        let Some(group) = fields.next().and_then(|value| value.parse::<i32>().ok()) else {
            continue;
        };
        let Some(state) = fields.next().and_then(|value| value.chars().next()) else {
            continue;
        };
        if wanted.contains(&group)
            && !matches!(state, 'Z' | 'X')
            && let Ok(number) = u32::try_from(group)
        {
            live.insert(number);
        }
    }
    Ok(live.into_iter().collect())
}

/// Sleep for one poll interval without overrunning `deadline`.
fn sleep_until(deadline: Instant) {
    let remaining = deadline.saturating_duration_since(Instant::now());
    std::thread::sleep(POLL_INTERVAL.min(remaining));
}

#[cfg(test)]
#[path = "supervisor_unix_tests.rs"]
mod tests;
