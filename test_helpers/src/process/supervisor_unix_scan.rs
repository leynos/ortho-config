//! Process-table scans for Unix supervisor-tree teardown.
//!
//! Enumeration happens while the supervisor's group is frozen. Linux reads
//! `/proc/<pid>/stat`; other supported Unix targets take `ps` snapshots. Both
//! answer the same questions: which process groups are beneath the root, and
//! which of those groups still has a live (non-zombie) member.

#[cfg(target_os = "linux")]
use cap_std::ambient_authority;
#[cfg(target_os = "linux")]
use cap_std::fs_utf8::Dir;
use nix::unistd::Pid;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io;
#[cfg(not(target_os = "linux"))]
use std::process::{Command, Output};
use std::time::Instant;

use super::sleep_until;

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
pub(super) fn await_stopped(root: u32, deadline: Instant) -> io::Result<RootState> {
    loop {
        match process_state(root, deadline)? {
            Some('T' | 't') => return Ok(RootState::Stopped),
            Some('Z' | 'X') | None => return Ok(RootState::Exited),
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

/// The process state character for `root`, or `None` once it has vanished.
#[cfg(target_os = "linux")]
pub(super) fn process_state(process_id: u32, _deadline: Instant) -> io::Result<Option<char>> {
    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    let relative_stat = format!("{process_id}/stat");
    let Some(stat) =
        super::super::read_proc_stat(|| proc_directory.read_to_string(relative_stat.as_str()))?
    else {
        return Ok(None);
    };
    let (state, _, _) = super::super::proc_stat_fields(&stat)?;
    Ok(Some(state))
}

/// The process state character for `root`, or `None` once it has vanished.
///
/// A normal non-zero exit with no output is the established no-match result.
/// A signal-terminated query or a query carrying a diagnostic is an error, so
/// it cannot be mistaken for a vanished process.
#[cfg(not(target_os = "linux"))]
pub(super) fn process_state(process_id: u32, deadline: Instant) -> io::Result<Option<char>> {
    let process_id = process_id.to_string();
    let output = run_ps(&["-o", "stat=", "-p", process_id.as_str()], deadline)?;
    if output.status.code() == Some(1) && output.stdout.is_empty() && output.stderr.is_empty() {
        return Ok(None);
    }
    let table = ps_table(output)?;
    let state = table.trim();
    if state.is_empty() {
        return Err(io::Error::other(
            "the platform's process-state query returned no state",
        ));
    }
    Ok(state.chars().next())
}

/// The distinct nested process groups beneath `root`.
pub(super) fn descendant_groups(
    root: u32,
    supervisor_group: Pid,
    caller_group: i32,
    deadline: Instant,
) -> io::Result<Vec<u32>> {
    let entries = process_snapshot(deadline)?;
    let groups_by_pid: HashMap<u32, i32> = entries
        .iter()
        .map(|entry| (entry.process_id, entry.group))
        .collect();
    let mut groups = BTreeSet::new();
    for process_id in descendants(&entries, root) {
        let Some(group) = groups_by_pid.get(&process_id).copied() else {
            continue;
        };
        if let Some(number) = nested_group_number(group, supervisor_group.as_raw(), caller_group) {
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
fn nested_group_number(group: i32, supervisor_group: i32, caller_group: i32) -> Option<u32> {
    if group <= 1 {
        return None;
    }
    if group == supervisor_group || group == caller_group {
        return None;
    }
    u32::try_from(group).ok()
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
    let output = run_ps(&["-A", "-o", "pid=,ppid=,pgid="], deadline)?;
    let table = ps_table(output)?;
    Ok(table.lines().filter_map(parse_process_entry).collect())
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

/// Run `ps` with `arguments` under the remaining teardown budget.
///
/// The shared runner enforces the deadline, so a wedged `ps` cannot hold
/// teardown past its budget. The caller decides whether a non-zero status is a
/// no-match result or an error.
#[cfg(not(target_os = "linux"))]
fn run_ps(arguments: &[&str], deadline: Instant) -> io::Result<Output> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "process-table query had no budget left",
        ));
    }
    let mut command = Command::new("ps");
    command.args(arguments);
    crate::process::run_with_deadline_until(command, remaining, deadline, "read the process table")
        .map_err(|error| io::Error::other(format!("{error:#}")))
}

/// Read a complete process table, rejecting a failed query.
#[cfg(not(target_os = "linux"))]
fn ps_table(output: Output) -> io::Result<String> {
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    Err(io::Error::other(format!(
        "reading the process table failed with {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim(),
    )))
}

/// The recorded groups that still have a live (non-zombie) member.
#[cfg(target_os = "linux")]
pub(super) fn groups_with_live_members(groups: &[u32], _deadline: Instant) -> io::Result<Vec<u32>> {
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    let wanted = wanted_groups(groups);
    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    let mut live = BTreeSet::new();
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
        if let Some(number) = live_group_number(group, state, &wanted) {
            live.insert(number);
        }
    }
    Ok(live.into_iter().collect())
}

/// The recorded groups that still have a live (non-zombie) member.
#[cfg(not(target_os = "linux"))]
pub(super) fn groups_with_live_members(groups: &[u32], deadline: Instant) -> io::Result<Vec<u32>> {
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    let wanted = wanted_groups(groups);
    let output = run_ps(&["-A", "-o", "pgid=,stat="], deadline)?;
    let table = ps_table(output)?;
    let mut live = BTreeSet::new();
    for line in table.lines() {
        let mut fields = line.split_whitespace();
        let Some(group) = fields.next().and_then(|value| value.parse::<i32>().ok()) else {
            continue;
        };
        let Some(state) = fields.next().and_then(|value| value.chars().next()) else {
            continue;
        };
        if let Some(number) = live_group_number(group, state, &wanted) {
            live.insert(number);
        }
    }
    Ok(live.into_iter().collect())
}

/// The recorded group numbers as the numeric form the process table reports.
fn wanted_groups(groups: &[u32]) -> HashSet<i32> {
    groups
        .iter()
        .filter_map(|group| i32::try_from(*group).ok())
        .collect()
}

/// The group number when the row names a live member of a wanted group.
fn live_group_number(group: i32, state: char, wanted: &HashSet<i32>) -> Option<u32> {
    if !wanted.contains(&group) || matches!(state, 'Z' | 'X') {
        return None;
    }
    u32::try_from(group).ok()
}

#[cfg(all(test, not(target_os = "linux")))]
mod tests {
    //! The `ps` row parser used on Unix targets without `/proc`.

    use super::parse_process_entry;

    /// A three-field row yields one process entry.
    #[test]
    fn a_process_row_yields_its_parent_and_group() {
        let entry = parse_process_entry("  123  45  45").expect("the row should parse");
        assert_eq!(entry.process_id, 123, "the row keeps its process ID");
        assert_eq!(entry.parent, 45, "the row keeps its parent ID");
        assert_eq!(entry.group, 45, "the row keeps its group ID");
    }

    /// A row without all three fields is ignored.
    #[test]
    fn an_incomplete_row_is_ignored() {
        assert!(
            parse_process_entry("123 45").is_none(),
            "a row without a group ID should be ignored",
        );
        assert!(
            parse_process_entry("garbage").is_none(),
            "a row without numeric fields should be ignored",
        );
    }
}
