//! Linux thread-group states for supervisor-tree scans.
//!
//! `/proc/<pid>/stat` describes the thread-group leader. A leader that is not
//! running—because it exited and remains a zombie, or because it is itself
//! stopped—can hide a running sibling thread, so the scan folds the leader's
//! state with its `/proc/<pid>/task` entries before reporting it. A group is
//! running if any thread is running, stopped if the only live threads are
//! stopped, and dead only when the whole group has exited. Every read is
//! bounded by the teardown deadline.

use cap_std::fs_utf8::Dir;
use std::io;
use std::time::Instant;

use super::super::super::{proc_stat_fields, process_entry_disappeared, read_proc_stat};
use super::{ProcessState, ensure_time_remaining};

/// The state reported when a zombie leader's task directory vanished.
///
/// A leader that also vanished is absent; a leader that still exists while its
/// thread group cannot be read is an error, because teardown must not treat an
/// uninspectable group as empty.
fn vanished_group_state(proc_directory: &Dir, process_id: u32) -> io::Result<Option<ProcessState>> {
    let relative_stat = format!("{process_id}/stat");
    match proc_directory.read_to_string(relative_stat.as_str()) {
        Ok(_) => Err(io::Error::other(
            "the thread group disappeared while its leader was a zombie",
        )),
        Err(stat_error) if process_entry_disappeared(&stat_error) => Ok(None),
        Err(stat_error) => Err(stat_error),
    }
}

/// One Linux process row with its thread group folded in.
///
/// The returned state is running if any thread is running, stopped if the only
/// live threads are stopped, and the leader's dead state when the whole group
/// has exited.
pub(super) fn linux_process_fields(
    proc_directory: &Dir,
    process_id: u32,
    deadline: Instant,
) -> io::Result<Option<(ProcessState, u32, i32, i32)>> {
    ensure_time_remaining(deadline, "reading the process table")?;
    let relative_stat = format!("{process_id}/stat");
    let Some(stat) = read_proc_stat(|| proc_directory.read_to_string(relative_stat.as_str()))?
    else {
        return Ok(None);
    };
    let (leader_char, parent, group, session) = proc_stat_fields(&stat)?;
    let leader_state = ProcessState::new(leader_char);
    let state = if leader_state.is_running() {
        leader_state
    } else {
        match live_thread_state(proc_directory, process_id, deadline, leader_state)? {
            Some(state) => state,
            None => return Ok(None),
        }
    };
    Ok(Some((state, parent, group, session)))
}

/// The state a non-running leader's thread group still carries.
///
/// Returns `None` when the leader itself vanished during the scan; such a
/// process is absent rather than confirmed dead. A leader that still exists
/// while its thread group cannot be read is an error: teardown must not treat
/// an uninspectable group as empty.
fn live_thread_state(
    proc_directory: &Dir,
    process_id: u32,
    deadline: Instant,
    leader_state: ProcessState,
) -> io::Result<Option<ProcessState>> {
    let relative_tasks = format!("{process_id}/task");
    let tasks = match proc_directory.read_dir(relative_tasks.as_str()) {
        Ok(tasks) => tasks,
        Err(error) if process_entry_disappeared(&error) => {
            return vanished_group_state(proc_directory, process_id);
        }
        Err(error) => return Err(error),
    };
    let mut stopped = None;
    for task_result in tasks {
        ensure_time_remaining(deadline, "reading a thread group")?;
        let task = task_result?;
        let Ok(thread_id) = task.file_name()?.parse::<u32>() else {
            continue;
        };
        let relative_stat = format!("{process_id}/task/{thread_id}/stat");
        let Some(stat) = read_proc_stat(|| proc_directory.read_to_string(relative_stat.as_str()))?
        else {
            continue;
        };
        let (state_char, ..) = proc_stat_fields(&stat)?;
        let state = ProcessState::new(state_char);
        if state.is_running() {
            return Ok(Some(state));
        }
        if state.is_live() {
            stopped = Some(state);
        }
    }
    Ok(Some(stopped.unwrap_or(leader_state)))
}

#[cfg(test)]
#[path = "supervisor_unix_threads_tests.rs"]
mod tests;
