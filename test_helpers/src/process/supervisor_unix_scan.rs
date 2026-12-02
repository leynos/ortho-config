//! Process-table scans for Unix supervisor-tree teardown.
//!
//! Enumeration happens while the supervisor's group is frozen. Linux reads
//! `/proc/<pid>/stat`; other supported Unix targets take `ps` snapshots. Both
//! answer which groups are beneath the root and which still have a live member.

#[cfg(target_os = "linux")]
use cap_std::ambient_authority;
#[cfg(target_os = "linux")]
use cap_std::fs_utf8::Dir;
use nix::unistd::Pid;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;
use std::time::Instant;

#[cfg(not(target_os = "linux"))]
#[path = "supervisor_unix_ps.rs"]
mod ps;

use super::sleep_until;

/// A process identifier used by the scans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct ProcessId(u32);

impl ProcessId {
    /// Wrap a raw process identifier.
    pub(super) const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// The raw identifier the process table reports.
    pub(super) const fn raw(self) -> u32 {
        self.0
    }
}

/// A process-group identifier signalled by teardown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct GroupId(i32);

impl GroupId {
    /// Wrap a raw process-group identifier.
    pub(super) const fn new(raw: i32) -> Self {
        Self(raw)
    }

    /// The raw identifier the process table reports.
    const fn raw(self) -> i32 {
        self.0
    }

    /// A positive group number fit for a report.
    fn number(self) -> Option<u32> {
        u32::try_from(self.0).ok()
    }
}

/// One process-table state character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ProcessState(char);

impl ProcessState {
    /// Wrap a state character from the process table.
    const fn new(state: char) -> Self {
        Self(state)
    }

    /// Whether the process can still run and write.
    pub(super) const fn is_live(self) -> bool {
        !matches!(self.0, 'Z' | 'X')
    }

    /// Whether the process is stopped.
    pub(super) const fn is_stopped(self) -> bool {
        matches!(self.0, 'T' | 't')
    }

    /// Whether the process has exited but has not been reaped.
    const fn is_dead(self) -> bool {
        matches!(self.0, 'Z' | 'X')
    }

    /// Whether the process could still start another descendant.
    pub(super) const fn is_running(self) -> bool {
        !self.is_stopped() && !self.is_dead()
    }
}

/// What the freeze step observed about the supervised root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RootState {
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
pub(super) fn await_stopped(root: ProcessId, deadline: Instant) -> io::Result<RootState> {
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

/// The process state for `root`, or `None` once it has vanished.
#[cfg(target_os = "linux")]
pub(super) fn process_state(
    process_id: ProcessId,
    _deadline: Instant,
) -> io::Result<Option<ProcessState>> {
    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    let relative_stat = format!("{}/stat", process_id.raw());
    let Some(stat) =
        super::super::read_proc_stat(|| proc_directory.read_to_string(relative_stat.as_str()))?
    else {
        return Ok(None);
    };
    let (state, _, _) = super::super::proc_stat_fields(&stat)?;
    Ok(Some(ProcessState::new(state)))
}

/// The process state for `root`, or `None` once it has vanished.
///
/// A normal non-zero exit with no output is the established no-match result.
/// A signal-terminated query or a query carrying a diagnostic is an error, so
/// it cannot be mistaken for a vanished process.
#[cfg(not(target_os = "linux"))]
pub(super) fn process_state(
    process_id: ProcessId,
    deadline: Instant,
) -> io::Result<Option<ProcessState>> {
    let process_id_text = process_id.raw().to_string();
    let output = ps::run_ps(&["-o", "stat=", "-p", process_id_text.as_str()], deadline)?;
    if ps::is_no_match(&output) {
        return Ok(None);
    }
    let table = ps::ps_table(&output)?;
    let state = table.trim();
    if state.is_empty() {
        return Err(io::Error::other(
            "the platform's process-state query returned no state",
        ));
    }
    Ok(state.chars().next().map(ProcessState::new))
}

/// The distinct nested process groups beneath `root`.
pub(super) fn descendant_groups(
    root: ProcessId,
    supervisor_group: Pid,
    caller_group: GroupId,
    deadline: Instant,
) -> io::Result<Vec<u32>> {
    let entries = process_snapshot(deadline)?;
    let groups_by_pid: HashMap<u32, i32> = entries
        .iter()
        .map(|entry| (entry.process_id, entry.group))
        .collect();
    let supervisor_number = GroupId::new(supervisor_group.as_raw());
    let mut groups = BTreeSet::new();
    for process_id in descendants(&entries, root) {
        let Some(group) = groups_by_pid.get(&process_id).copied() else {
            continue;
        };
        if let Some(number) =
            nested_group_number(GroupId::new(group), supervisor_number, caller_group)
        {
            groups.insert(number);
        }
    }
    Ok(groups.into_iter().collect())
}

/// The group number when `group` is a signallable nested group.
///
/// Groups 0 and 1 are never signalled, members of the supervisor's own group
/// die with it rather than with a nested-group kill, and the caller's own
/// group is never signalled.
fn nested_group_number(
    group: GroupId,
    supervisor_group: GroupId,
    caller_group: GroupId,
) -> Option<u32> {
    if group.raw() <= 1 {
        return None;
    }
    if group == supervisor_group || group == caller_group {
        return None;
    }
    group.number()
}

/// Every process identifier reachable from `root` through parent links.
fn descendants(entries: &[ProcessEntry], root: ProcessId) -> Vec<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for entry in entries {
        children
            .entry(entry.parent)
            .or_default()
            .push(entry.process_id);
    }
    let mut seen = HashSet::new();
    let mut frontier = vec![root.raw()];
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
fn process_snapshot(_deadline: Instant) -> io::Result<Vec<ProcessEntry>> {
    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    let mut entries = Vec::new();
    for entry_result in proc_directory.read_dir(".")? {
        let entry = entry_result?;
        let Ok(process_id) = entry.file_name()?.parse::<u32>() else {
            continue;
        };
        let relative_stat = format!("{process_id}/stat");
        let Some(stat) =
            super::super::read_proc_stat(|| proc_directory.read_to_string(relative_stat.as_str()))?
        else {
            continue;
        };
        let (_, parent, group) = super::super::proc_stat_fields(&stat)?;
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
fn process_snapshot(deadline: Instant) -> io::Result<Vec<ProcessEntry>> {
    ps::snapshot(deadline)
}

/// Which members of a recorded group matter to a teardown step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MemberKind {
    /// A non-zombie member: teardown has not finished with the group.
    Live,
    /// A member that could still start another descendant.
    Running,
}

impl MemberKind {
    /// Whether `state` is a member of this kind.
    const fn accepts(self, state: ProcessState) -> bool {
        match self {
            Self::Live => state.is_live(),
            Self::Running => state.is_running(),
        }
    }
}

/// The recorded groups that still have a live (non-zombie) member.
pub(super) fn groups_with_live_members(groups: &[u32], deadline: Instant) -> io::Result<Vec<u32>> {
    groups_with_members(groups, deadline, MemberKind::Live)
}

/// The recorded groups that still have a member that could start a child.
pub(super) fn groups_with_running_members(
    groups: &[u32],
    deadline: Instant,
) -> io::Result<Vec<u32>> {
    groups_with_members(groups, deadline, MemberKind::Running)
}

/// The recorded groups that still have a member matching `kind`.
fn groups_with_members(
    groups: &[u32],
    deadline: Instant,
    kind: MemberKind,
) -> io::Result<Vec<u32>> {
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    let wanted = wanted_groups(groups);
    let mut matched = BTreeSet::new();
    for (group, state) in group_members(&wanted, deadline)? {
        if let Some(number) = member_group_number(group, state, &wanted, kind) {
            matched.insert(number);
        }
    }
    Ok(matched.into_iter().collect())
}

/// Members of the wanted groups, read from `/proc`.
#[cfg(target_os = "linux")]
fn group_members(
    wanted: &HashSet<GroupId>,
    _deadline: Instant,
) -> io::Result<Vec<(GroupId, ProcessState)>> {
    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    let mut members = Vec::new();
    for entry_result in proc_directory.read_dir(".")? {
        let entry = entry_result?;
        let Ok(process_id) = entry.file_name()?.parse::<u32>() else {
            continue;
        };
        let relative_stat = format!("{process_id}/stat");
        let Some(stat) =
            super::super::read_proc_stat(|| proc_directory.read_to_string(relative_stat.as_str()))?
        else {
            continue;
        };
        let (state, _, group) = super::super::proc_stat_fields(&stat)?;
        let member_group = GroupId::new(group);
        if wanted.contains(&member_group) {
            members.push((member_group, ProcessState::new(state)));
        }
    }
    Ok(members)
}

/// Members of the wanted groups, read through `ps`.
#[cfg(not(target_os = "linux"))]
fn group_members(
    wanted: &HashSet<GroupId>,
    deadline: Instant,
) -> io::Result<Vec<(GroupId, ProcessState)>> {
    let output = ps::run_ps(&["-A", "-o", "pgid=,stat="], deadline)?;
    let table = ps::ps_table(&output)?;
    let mut members = Vec::new();
    for line in table.lines() {
        let mut fields = line.split_whitespace();
        let Some(group) = fields.next().and_then(|value| value.parse::<i32>().ok()) else {
            continue;
        };
        let Some(state) = fields.next().and_then(|value| value.chars().next()) else {
            continue;
        };
        let member_group = GroupId::new(group);
        if wanted.contains(&member_group) {
            members.push((member_group, ProcessState::new(state)));
        }
    }
    Ok(members)
}

/// The recorded group numbers as the numeric form the process table reports.
fn wanted_groups(groups: &[u32]) -> HashSet<GroupId> {
    groups
        .iter()
        .filter_map(|group| i32::try_from(*group).ok().map(GroupId::new))
        .collect()
}

/// The group number when the row names a member matching `kind`.
fn member_group_number(
    group: GroupId,
    state: ProcessState,
    wanted: &HashSet<GroupId>,
    kind: MemberKind,
) -> Option<u32> {
    if !wanted.contains(&group) || !kind.accepts(state) {
        return None;
    }
    group.number()
}
