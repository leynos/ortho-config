//! Process-liveness and stopped-state probes for supervisor teardown tests.
//!
//! Linux reads `/proc/<pid>/stat`; other Unix targets ask `ps`. A zombie is not
//! live: it cannot write and cannot refuse a signal, so it does not count as a
//! survivor. Every wait here is bounded by its caller's limit.

#[cfg(not(target_os = "linux"))]
use nix::errno::Errno;
#[cfg(not(target_os = "linux"))]
use nix::sys::signal::kill;
#[cfg(not(target_os = "linux"))]
use nix::unistd::Pid;
use process_wrap::std::ChildWrapper;
#[cfg(not(target_os = "linux"))]
use std::process::Command;
use std::time::{Duration, Instant};

/// Whether `process_id` is a live, non-zombie process before `deadline`.
pub(super) fn process_is_active(process_id: u32, deadline: Instant) -> std::io::Result<bool> {
    #[cfg(target_os = "linux")]
    {
        process_state_of(process_id, deadline)?
            .map_or(Ok(false), |state| Ok(!matches!(state, 'Z' | 'X')))
    }
    #[cfg(not(target_os = "linux"))]
    {
        active_without_proc(process_id, deadline)
    }
}

/// Non-Linux liveness check: signal zero, then read the state for a zombie.
#[cfg(not(target_os = "linux"))]
fn active_without_proc(process_id: u32, deadline: Instant) -> std::io::Result<bool> {
    let raw = i32::try_from(process_id).map_err(|_| std::io::Error::other("invalid process ID"))?;
    match kill(Pid::from_raw(raw), None) {
        // `EPERM` means the process exists but this caller may not signal it,
        // so it takes the same state check as a successful probe.
        Ok(()) | Err(Errno::EPERM) => {
            Ok(process_state(raw, deadline)?.is_none_or(|state| !matches!(state, 'Z' | 'X')))
        }
        Err(Errno::ESRCH) => Ok(false),
        Err(error) => Err(std::io::Error::from(error)),
    }
}

/// The first state character reported by `ps`, when the process exists.
///
/// A normal non-zero exit with no output is the no-match result. A
/// signal-terminated query, a query carrying a diagnostic, or a successful
/// query with no state is an error, so it cannot be mistaken for a vanished
/// process.
#[cfg(not(target_os = "linux"))]
fn process_state(raw: i32, deadline: Instant) -> std::io::Result<Option<char>> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "process-state query had no budget left",
        ));
    }
    let mut command = Command::new("ps");
    command.args(["-o", "stat=", "-p"]).arg(raw.to_string());
    let output = crate::process::run_with_deadline_until(
        command,
        remaining,
        deadline,
        "read a process state for liveness",
    )
    .map_err(|error| std::io::Error::other(format!("{error:#}")))?;
    if output.status.code().is_none() {
        return Err(std::io::Error::other(format!(
            "process-state query was terminated by a signal: {}",
            output.status,
        )));
    }
    if !output.status.success() {
        if output.stdout.is_empty() && output.stderr.is_empty() {
            return Ok(None);
        }
        return Err(std::io::Error::other(format!(
            "process-state query failed with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim(),
        )));
    }
    let state = String::from_utf8_lossy(&output.stdout);
    let trimmed = state.trim();
    if trimmed.is_empty() {
        return Err(std::io::Error::other(
            "the platform's process-state query returned no state",
        ));
    }
    Ok(trimmed.chars().next())
}

/// The first state character from `/proc`, when the process exists.
#[cfg(target_os = "linux")]
fn linux_process_state(process_id: u32, _deadline: Instant) -> std::io::Result<Option<char>> {
    use cap_std::ambient_authority;
    use cap_std::fs_utf8::Dir;

    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    let relative_stat = format!("{process_id}/stat");
    let Some(stat) = super::super::super::read_proc_stat(|| {
        proc_directory.read_to_string(relative_stat.as_str())
    })?
    else {
        return Ok(None);
    };
    let (state, _, _) = super::super::super::proc_stat_fields(&stat)?;
    Ok(Some(state))
}

/// Wait until `process_id` is stopped, giving up at `limit`.
pub(super) fn wait_until_stopped(process_id: u32, limit: Duration) -> std::io::Result<()> {
    let deadline = Instant::now() + limit;
    loop {
        if process_state_of(process_id, deadline)? == Some('T') {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("process {process_id} was not stopped before the bound"),
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The state character for `process_id`, when the platform can report it.
fn process_state_of(process_id: u32, deadline: Instant) -> std::io::Result<Option<char>> {
    #[cfg(target_os = "linux")]
    {
        linux_process_state(process_id, deadline)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let raw =
            i32::try_from(process_id).map_err(|_| std::io::Error::other("invalid process ID"))?;
        process_state(raw, deadline)
    }
}

/// Wait until `process_id` is no longer live, giving up at `limit`.
pub(super) fn wait_until_inactive(process_id: u32, limit: Duration) -> std::io::Result<()> {
    let deadline = Instant::now() + limit;
    while process_is_active(process_id, deadline)? {
        if Instant::now() >= deadline {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("process {process_id} was still active after {limit:?}"),
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// Wait until the wrapper can reap `child`, giving up at `limit`.
pub(super) fn wait_for_status(
    child: &mut dyn ChildWrapper,
    limit: Duration,
) -> std::io::Result<()> {
    let deadline = Instant::now() + limit;
    loop {
        if child.try_wait()?.is_some() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "the supervised root was not reapable before the bound",
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
