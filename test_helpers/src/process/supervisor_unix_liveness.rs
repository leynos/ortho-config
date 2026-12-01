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

/// Whether `process_id` is a live, non-zombie process.
pub(super) fn process_is_active(process_id: u32) -> std::io::Result<bool> {
    #[cfg(target_os = "linux")]
    {
        process_state_of(process_id)?.map_or(Ok(false), |state| Ok(!matches!(state, 'Z' | 'X')))
    }
    #[cfg(not(target_os = "linux"))]
    {
        active_without_proc(process_id)
    }
}

/// Non-Linux liveness check: signal zero, then read the state for a zombie.
#[cfg(not(target_os = "linux"))]
fn active_without_proc(process_id: u32) -> std::io::Result<bool> {
    let raw = i32::try_from(process_id).map_err(|_| std::io::Error::other("invalid process ID"))?;
    match kill(Pid::from_raw(raw), None) {
        Ok(()) => Ok(process_state(raw).is_none_or(|state| !matches!(state, 'Z' | 'X'))),
        Err(Errno::ESRCH) => Ok(false),
        Err(error) => Err(std::io::Error::from(error)),
    }
}

/// The first state character reported by `ps`, when the process exists.
#[cfg(not(target_os = "linux"))]
fn process_state(raw: i32) -> Option<char> {
    let output = Command::new("ps")
        .args(["-o", "stat=", "-p"])
        .arg(raw.to_string())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| {
            String::from_utf8_lossy(&output.stdout)
                .trim()
                .chars()
                .next()
        })
        .flatten()
}

/// The first state character from `/proc`, when the process exists.
#[cfg(target_os = "linux")]
fn linux_process_state(process_id: u32) -> std::io::Result<Option<char>> {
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
        if process_state_of(process_id)? == Some('T') {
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
fn process_state_of(process_id: u32) -> std::io::Result<Option<char>> {
    #[cfg(target_os = "linux")]
    {
        linux_process_state(process_id)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let raw =
            i32::try_from(process_id).map_err(|_| std::io::Error::other("invalid process ID"))?;
        Ok(process_state(raw))
    }
}

/// Wait until `process_id` is no longer live, giving up at `limit`.
pub(super) fn wait_until_inactive(process_id: u32, limit: Duration) -> std::io::Result<()> {
    let deadline = Instant::now() + limit;
    while process_is_active(process_id)? {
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
