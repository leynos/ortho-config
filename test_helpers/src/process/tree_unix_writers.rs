//! Writer detection for an owned Unix process group after its root is reaped.
//!
//! Linux inspects the process table under `/proc`; other Unix targets ask the
//! kernel whether the group still exists. The scan runs inside the caller's
//! remaining operation or cleanup time: it takes the smaller of the bounded
//! scan budget and the deadline the tree owner last recorded, so a slow scan
//! cannot extend the operation behind the runner's back.

#[cfg(target_os = "linux")]
use cap_std::ambient_authority;
#[cfg(target_os = "linux")]
use cap_std::fs_utf8::Dir;
#[cfg(not(target_os = "linux"))]
use nix::errno::Errno;
#[cfg(not(target_os = "linux"))]
use nix::sys::signal::killpg;
use nix::unistd::Pid;
use std::io;
#[cfg(target_os = "linux")]
use std::time::Duration;
use std::time::Instant;

#[cfg(target_os = "linux")]
use super::supervisor;

#[cfg(all(test, target_os = "linux"))]
#[path = "tree_unix_writers_tests.rs"]
mod tests;

/// The bounded scan budget for one writer check in `try_wait`.
#[cfg(target_os = "linux")]
const WRITER_SCAN_BUDGET: Duration = Duration::from_secs(5);

/// Whether `group` still contains a live writer before `scan_deadline`.
///
/// The scan deadline caps the scan's own budget. An expired bound fails with
/// [`io::ErrorKind::TimedOut`] before the process table is read, letting the
/// caller report the tree as unconfirmed rather than spending a fresh
/// allowance.
#[cfg(target_os = "linux")]
pub(super) fn group_has_writers(group: Pid, scan_deadline: Option<Instant>) -> io::Result<bool> {
    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    group_has_writers_in(&proc_directory, group, scan_deadline)
}

/// Classify one opened process table for `group`.
#[cfg(target_os = "linux")]
pub(super) fn group_has_writers_in(
    proc_directory: &Dir,
    group: Pid,
    scan_deadline: Option<Instant>,
) -> io::Result<bool> {
    let scan_cap = Instant::now() + WRITER_SCAN_BUDGET;
    let deadline = scan_deadline.map_or(scan_cap, |bound| bound.min(scan_cap));
    if Instant::now() >= deadline {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "process-group writer scan exceeded the operation deadline",
        ));
    }
    for entry_result in proc_directory.read_dir(".")? {
        if proc_entry_has_writer(proc_directory, &entry_result?, group, deadline)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether one `/proc` entry is a live process with a writer in `group`.
///
/// The entry's leader row is folded with its thread-group state, so a zombie
/// leader with a live sibling thread still counts as a writer while a plain
/// zombie does not. Non-process entries and processes that vanished mid-scan
/// count as absent.
#[cfg(target_os = "linux")]
fn proc_entry_has_writer(
    proc_directory: &Dir,
    directory_entry: &cap_std::fs_utf8::DirEntry,
    group: Pid,
    deadline: Instant,
) -> io::Result<bool> {
    let name = directory_entry.file_name()?;
    let Ok(process_id) = name.parse::<u32>() else {
        return Ok(false);
    };
    supervisor::linux_entry_is_writer(proc_directory, process_id, group.as_raw(), deadline)
}

/// Whether `group` still exists on a Unix target without `/proc`.
///
/// The kernel answers the group liveness question directly, so no deadline is
/// carried here.
#[cfg(not(target_os = "linux"))]
pub(super) fn group_has_writers(group: Pid, _scan_deadline: Option<Instant>) -> io::Result<bool> {
    match killpg(group, None) {
        Ok(()) => Ok(true),
        Err(Errno::ESRCH) => Ok(false),
        Err(error) => Err(io::Error::from(error)),
    }
}
