//! Process-table scans for Unix supervisor-tree teardown.
//!
//! Enumeration happens while the supervisor's group is frozen. Linux reads
//! `/proc/<pid>/stat`; other supported Unix targets take `ps` snapshots. Both
//! answer which groups are beneath the root and which still have a live member.
//! Identifiers and the process-state model live in the `ids` submodule, and
//! root-stop waiting lives in `stop`; both are re-exported here so callers keep
//! using the `scan` facade.

#[cfg(target_os = "linux")]
use cap_std::ambient_authority;
#[cfg(target_os = "linux")]
use cap_std::fs_utf8::Dir;
#[cfg(not(target_os = "linux"))]
use nix::errno::Errno;
use nix::unistd::Pid;
use std::collections::{BTreeSet, HashMap};
use std::io;
use std::time::Instant;

#[path = "supervisor_unix_forest.rs"]
mod forest;
#[path = "supervisor_unix_ids.rs"]
mod ids;
#[path = "supervisor_unix_members.rs"]
mod members;
#[cfg(any(not(target_os = "linux"), test))]
#[path = "supervisor_unix_parse.rs"]
mod parse;
#[cfg(any(not(target_os = "linux"), test))]
#[path = "supervisor_unix_ps.rs"]
mod ps;
#[path = "supervisor_unix_stop.rs"]
mod stop;
#[cfg(target_os = "linux")]
#[path = "supervisor_unix_threads.rs"]
mod threads;

use forest::{ProcessEntry, descendants};
use ids::nested_group_number;

pub(super) use ids::{GroupId, ProcessId, ProcessState};
pub(super) use stop::{RootState, await_stopped};

/// One Linux process row with its thread group folded in.
///
/// The supervisor tree writer check uses this same fold so a zombie leader
/// with a live thread is still treated as a writer.
#[cfg(target_os = "linux")]
pub(super) fn linux_process_fields(
    proc_directory: &Dir,
    process_id: u32,
    deadline: Instant,
) -> io::Result<Option<(ProcessState, u32, i32, i32)>> {
    threads::linux_process_fields(proc_directory, process_id, deadline)
}

/// The process state for `root`, or `None` once it has vanished.
#[cfg(target_os = "linux")]
pub(super) fn process_state(
    process_id: ProcessId,
    deadline: Instant,
) -> io::Result<Option<ProcessState>> {
    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    Ok(
        threads::linux_process_fields(&proc_directory, process_id.raw(), deadline)?
            .map(|fields| fields.0),
    )
}

/// Refuse to start another read once the teardown budget has expired.
pub(super) fn ensure_time_remaining(deadline: Instant, operation: &str) -> io::Result<()> {
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("{operation} exceeded the teardown budget"),
        ));
    }
    Ok(())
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
    ensure_time_remaining(deadline, "scanning the supervised tree")?;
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

/// The distinct groups of every process in `session`.
///
/// A process re-parented after its own parent exits remains in the session,
/// so this scan still reaches a build script that Cargo orphaned before
/// teardown began. A process that calls `setsid` leaves the session and is
/// outside this boundary, as ADR-0037 records.
#[cfg(target_os = "linux")]
pub(super) fn session_groups(
    session: i32,
    supervisor_group: Pid,
    caller_group: GroupId,
    deadline: Instant,
) -> io::Result<Vec<u32>> {
    ensure_scannable_session(session)?;
    ensure_time_remaining(deadline, "scanning the supervised session")?;
    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    let supervisor_number = GroupId::new(supervisor_group.as_raw());
    let mut groups = BTreeSet::new();
    for entry_result in proc_directory.read_dir(".")? {
        ensure_time_remaining(deadline, "scanning the supervised session")?;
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
        let (_, _, group, member_session) = super::super::proc_stat_fields(&stat)?;
        if member_session != session {
            continue;
        }
        if let Some(number) =
            nested_group_number(GroupId::new(group), supervisor_number, caller_group)
        {
            groups.insert(number);
        }
    }
    Ok(groups.into_iter().collect())
}

/// The same session scan on Unix targets without `/proc`.
///
/// `ps` on macOS has no numeric session-ID keyword, so membership is queried
/// per process with `getsid`. A process that vanished between the table read
/// and the query is not a member.
#[cfg(not(target_os = "linux"))]
pub(super) fn session_groups(
    session: i32,
    supervisor_group: Pid,
    caller_group: GroupId,
    deadline: Instant,
) -> io::Result<Vec<u32>> {
    ensure_scannable_session(session)?;
    ensure_time_remaining(deadline, "scanning the supervised session")?;
    let output = ps::run_ps(&["-A", "-o", "pid=,pgid="], deadline)?;
    let table = ps::ps_table(&output)?;
    let supervisor_number = GroupId::new(supervisor_group.as_raw());
    let mut groups = BTreeSet::new();
    for line in table.lines() {
        ensure_time_remaining(deadline, "scanning the supervised session")?;
        let mut fields = line.split_whitespace();
        let Some(process_id) = fields.next().and_then(|value| value.parse::<i32>().ok()) else {
            continue;
        };
        let Some(group) = fields.next().and_then(|value| value.parse::<i32>().ok()) else {
            continue;
        };
        if !process_is_in_session(process_id, session)? {
            continue;
        }
        if let Some(number) =
            nested_group_number(GroupId::new(group), supervisor_number, caller_group)
        {
            groups.insert(number);
        }
    }
    Ok(groups.into_iter().collect())
}

/// Refuse a reserved session identifier.
fn ensure_scannable_session(session: i32) -> io::Result<()> {
    if session <= 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "refusing to scan a reserved session",
        ));
    }
    Ok(())
}

/// Whether the process is in `session`, treating a vanished process as absent.
#[cfg(not(target_os = "linux"))]
fn process_is_in_session(process_id: i32, session: i32) -> io::Result<bool> {
    match nix::unistd::getsid(Some(Pid::from_raw(process_id))) {
        Ok(member_session) => Ok(member_session.as_raw() == session),
        Err(Errno::ESRCH) => Ok(false),
        Err(error) => Err(io::Error::from(error)),
    }
}

/// Read the process table while the supervisor is frozen.
#[cfg(target_os = "linux")]
fn process_snapshot(deadline: Instant) -> io::Result<Vec<ProcessEntry>> {
    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    let mut entries = Vec::new();
    for entry_result in proc_directory.read_dir(".")? {
        ensure_time_remaining(deadline, "reading the process table")?;
        let entry = entry_result?;
        let Ok(process_id) = entry.file_name()?.parse::<u32>() else {
            continue;
        };
        let Some((state, parent, group, _session)) =
            threads::linux_process_fields(&proc_directory, process_id, deadline)?
        else {
            continue;
        };
        entries.push(ProcessEntry {
            process_id,
            parent,
            group,
            state,
        });
    }
    Ok(entries)
}

/// Read the process table through `ps` on Unix targets without `/proc`.
#[cfg(not(target_os = "linux"))]
fn process_snapshot(deadline: Instant) -> io::Result<Vec<ProcessEntry>> {
    ps::snapshot(deadline)
}

/// The recorded groups that still have a live (non-zombie) member.
pub(super) fn groups_with_live_members(groups: &[u32], deadline: Instant) -> io::Result<Vec<u32>> {
    members::groups_with_live_members(groups, deadline)
}

/// The recorded groups that still have a member that could start a child.
pub(super) fn groups_with_running_members(
    groups: &[u32],
    deadline: Instant,
) -> io::Result<Vec<u32>> {
    members::groups_with_running_members(groups, deadline)
}
