//! Linux thread-group states for supervisor-tree scans.
//!
//! `/proc/<pid>/stat` describes the thread-group leader. A leader that has
//! exited can remain a zombie while other threads in its group still run, so
//! the scan folds the leader's state with its `/proc/<pid>/task` entries
//! before reporting it. A group is running if any thread is running, stopped
//! if the only live threads are stopped, and dead only when the whole group
//! has exited. Every read is bounded by the teardown deadline.

use cap_std::fs_utf8::Dir;
use std::io;
use std::time::Instant;

use super::super::super::{proc_stat_fields, process_entry_disappeared, read_proc_stat};
use super::{ProcessState, ensure_time_remaining};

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
    let state = if leader_state.is_dead() {
        live_thread_state(proc_directory, process_id, deadline, leader_state)?
    } else {
        leader_state
    };
    Ok(Some((state, parent, group, session)))
}

/// The state a zombie leader's thread group still carries.
fn live_thread_state(
    proc_directory: &Dir,
    process_id: u32,
    deadline: Instant,
    leader_state: ProcessState,
) -> io::Result<ProcessState> {
    let relative_tasks = format!("{process_id}/task");
    let tasks = match proc_directory.read_dir(relative_tasks.as_str()) {
        Ok(tasks) => tasks,
        Err(error) if process_entry_disappeared(&error) => return Ok(leader_state),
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
            return Ok(state);
        }
        if state.is_live() {
            stopped = Some(state);
        }
    }
    Ok(stopped.unwrap_or(leader_state))
}
