//! Linux liveness folding for test-owned child processes.
//!
//! Linux keeps a zombie thread-group leader while sibling threads remain
//! live. This module folds `/proc/<pid>/stat` with the task states so the
//! liveness probe answers for the whole process. A pass missing a thread entry
//! is inconclusive and repeats; only a complete pass with no disappeared
//! entry and no live thread reports the process inactive.

use cap_std::ambient_authority;
use cap_std::fs_utf8::Dir;
use std::io;
use std::time::{Duration, Instant};

/// The bound on repeated task-directory passes.
///
/// A retry is needed only when a task entry vanished mid-pass, so this bound
/// protects against a continuously changing `/proc` entry rather than setting
/// the normal latency of the liveness probe.
const LIVENESS_SCAN_BOUND: Duration = Duration::from_secs(5);

/// How long to wait before repeating an inconclusive task pass.
const LIVENESS_RETRY_INTERVAL: Duration = Duration::from_millis(10);

/// Whether `process_id` is active, folding its thread group.
///
/// Returns `Ok(true)` while the leader or any thread can run, `Ok(false)`
/// once the process or its whole thread group is gone, and an error when the
/// process table cannot be read or a zombie leader's thread group cannot be
/// inspected.
pub(super) fn process_is_active(process_id: u32) -> io::Result<bool> {
    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    let stat_path = format!("{process_id}/stat");
    let Some(leader_state) = read_process_state(&proc_directory, stat_path.as_str())? else {
        return Ok(false);
    };
    if !matches!(leader_state, 'Z' | 'X') {
        return Ok(true);
    }
    let deadline = Instant::now() + LIVENESS_SCAN_BOUND;
    loop {
        match live_thread_exists(&proc_directory, process_id) {
            Ok(Some(live)) => return Ok(live),
            Ok(None) => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "the thread group kept changing before a complete liveness pass",
                    ));
                }
                std::thread::sleep(LIVENESS_RETRY_INTERVAL.min(remaining));
            }
            Err(error) if process_entry_disappeared(&error) => {
                return check_vanished_thread_group(&proc_directory, stat_path.as_str(), &error);
            }
            Err(error) => return Err(error),
        }
    }
}

/// Classify a thread-group read whose task directory vanished.
///
/// A leader that still exists while its thread group cannot be read is an
/// error: an uninspectable group is never a confirmed termination. A leader
/// that vanished is absent.
fn check_vanished_thread_group(
    proc_directory: &Dir,
    stat_path: &str,
    error: &io::Error,
) -> io::Result<bool> {
    match proc_directory.read_to_string(stat_path) {
        Ok(_) => Err(io::Error::other(format!(
            "the thread group disappeared while its leader was a zombie: {error}"
        ))),
        Err(stat_error) if process_entry_disappeared(&stat_error) => Ok(false),
        Err(stat_error) => Err(stat_error),
    }
}

/// Whether any thread in `process_id`'s group is live.
///
/// Returns `Ok(None)` when a thread entry disappears during the pass, because
/// an incomplete pass cannot prove the group inactive.
fn live_thread_exists(proc_directory: &Dir, process_id: u32) -> io::Result<Option<bool>> {
    for entry_result in proc_directory.read_dir(format!("{process_id}/task"))? {
        let entry = match entry_result {
            Ok(entry) => entry,
            Err(error) if process_entry_disappeared(&error) => return Ok(None),
            Err(error) => return Err(error),
        };
        let Ok(thread_id) = entry.file_name()?.parse::<u32>() else {
            continue;
        };
        let relative = format!("{process_id}/task/{thread_id}/stat");
        let Some(state) = read_process_state(proc_directory, relative.as_str())? else {
            return Ok(None);
        };
        if !matches!(state, 'Z' | 'X') {
            return Ok(Some(true));
        }
    }
    Ok(Some(false))
}

/// Read one process state character, or `None` when the process vanished.
fn read_process_state(proc_directory: &Dir, relative: &str) -> io::Result<Option<char>> {
    let stat = match proc_directory.read_to_string(relative) {
        Ok(stat) => stat,
        Err(error) if process_entry_disappeared(&error) => return Ok(None),
        Err(error) => return Err(error),
    };
    let (_, fields) = stat
        .rsplit_once(')')
        .ok_or_else(|| io::Error::other("malformed process stat"))?;
    let state = fields
        .split_whitespace()
        .next()
        .and_then(|value| value.chars().next())
        .ok_or_else(|| io::Error::other("missing process state"))?;
    Ok(Some(state))
}

/// Whether an error means the process-table entry vanished.
fn process_entry_disappeared(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound || error.raw_os_error() == Some(nix::libc::ESRCH)
}
