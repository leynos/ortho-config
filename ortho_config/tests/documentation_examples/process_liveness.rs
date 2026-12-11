//! Cross-platform liveness probe for test-owned child processes.
//!
//! Several regressions must distinguish a process that is still able to write
//! from one that has terminated. On Unix a killed but unreaped process is a
//! zombie: `kill(pid, 0)` still reports it, so the process-table state decides.
//! On Windows an exited process object signals, so a zero-time wait decides.
//!
//! The probe is read-only and answers only for a process the caller started.
//! On Unix targets without `/proc`, the `ps` query runs through the shared
//! subprocess runner so a wedged `ps` cannot outlive the caller's bound.

#[cfg(all(unix, not(target_os = "linux")))]
use rstest::rstest;

/// Whether `process_id` is a live, non-zombie process.
///
/// Returns `Ok(true)` while any thread of the process can still run and
/// write, `Ok(false)` once the whole process has exited or vanished, and an
/// error when the process table cannot be read or a zombie leader's thread
/// group cannot be inspected.
#[cfg(unix)]
pub(super) fn process_is_active(process_id: u32) -> std::io::Result<bool> {
    #[cfg(target_os = "linux")]
    {
        linux_process_is_active(process_id)
    }
    #[cfg(not(target_os = "linux"))]
    {
        use std::process::Command;
        use std::time::Duration;

        /// The bound on one `ps` state query.
        const PS_STATE_BOUND: Duration = Duration::from_secs(5);

        let raw_process_id =
            i32::try_from(process_id).map_err(|_| std::io::Error::other("invalid process ID"))?;
        let mut command = Command::new("ps");
        command
            .args(["-o", "stat=", "-p"])
            .arg(raw_process_id.to_string());
        let output = test_helpers::process::run_with_deadline(
            command,
            PS_STATE_BOUND,
            "read a process state for liveness",
        )
        .map_err(|error| std::io::Error::other(format!("{error:#}")))?;
        classify_state_output(output.status, &output.stdout, &output.stderr)
    }
}

/// Linux liveness: fold a zombie leader with its thread-group states.
///
/// A thread-group leader can be a zombie while other threads still run, so a
/// dead leader alone does not prove the process inactive. A vanished leader is
/// absent; a leader whose thread group cannot be read is an error, never a
/// confirmed termination.
#[cfg(target_os = "linux")]
fn linux_process_is_active(process_id: u32) -> std::io::Result<bool> {
    use cap_std::ambient_authority;
    use cap_std::fs_utf8::Dir;

    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    let stat_path = format!("{process_id}/stat");
    let Some(leader_state) = read_process_state(&proc_directory, stat_path.as_str())? else {
        return Ok(false);
    };
    if !matches!(leader_state, 'Z' | 'X') {
        return Ok(true);
    }
    match live_thread_exists(&proc_directory, process_id) {
        Ok(live) => Ok(live),
        Err(error) if process_entry_disappeared(&error) => {
            match proc_directory.read_to_string(stat_path.as_str()) {
                Ok(_) => Err(std::io::Error::other(
                    "the thread group disappeared while its leader was a zombie",
                )),
                Err(stat_error) if process_entry_disappeared(&stat_error) => Ok(false),
                Err(stat_error) => Err(stat_error),
            }
        }
        Err(error) => Err(error),
    }
}

/// Whether any thread in `process_id`'s group is live.
#[cfg(target_os = "linux")]
fn live_thread_exists(
    proc_directory: &cap_std::fs_utf8::Dir,
    process_id: u32,
) -> std::io::Result<bool> {
    for entry_result in proc_directory.read_dir(format!("{process_id}/task"))? {
        let entry = entry_result?;
        let Ok(thread_id) = entry.file_name()?.parse::<u32>() else {
            continue;
        };
        let relative = format!("{process_id}/task/{thread_id}/stat");
        let Some(state) = read_process_state(proc_directory, relative.as_str())? else {
            continue;
        };
        if !matches!(state, 'Z' | 'X') {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Read one process state character, or `None` when the process vanished.
#[cfg(target_os = "linux")]
fn read_process_state(
    proc_directory: &cap_std::fs_utf8::Dir,
    relative: &str,
) -> std::io::Result<Option<char>> {
    let stat = match proc_directory.read_to_string(relative) {
        Ok(stat) => stat,
        Err(error) if process_entry_disappeared(&error) => return Ok(None),
        Err(error) => return Err(error),
    };
    let (_, fields) = stat
        .rsplit_once(')')
        .ok_or_else(|| std::io::Error::other("malformed process stat"))?;
    let state = fields
        .split_whitespace()
        .next()
        .and_then(|value| value.chars().next())
        .ok_or_else(|| std::io::Error::other("missing process state"))?;
    Ok(Some(state))
}

/// Whether an error means the process-table entry vanished.
#[cfg(target_os = "linux")]
fn process_entry_disappeared(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound || error.raw_os_error() == Some(nix::libc::ESRCH)
}

/// Classify one `ps` state query result.
///
/// Exit code 1 with no output is the platform's established no-match result.
/// A signal-terminated query, any other non-zero exit, or a successful exit
/// with no state is a query error: none establishes that the process has gone.
#[cfg(all(unix, not(target_os = "linux")))]
fn classify_state_output(
    status: std::process::ExitStatus,
    stdout: &[u8],
    stderr: &[u8],
) -> std::io::Result<bool> {
    let Some(code) = status.code() else {
        return Err(std::io::Error::other(format!(
            "process-state query was terminated by a signal: {status}",
        )));
    };
    if code != 0 {
        if code != 1 {
            return Err(state_query_error(status, stderr));
        }
        if !stdout.is_empty() {
            return Err(state_query_error(status, stderr));
        }
        if !stderr.is_empty() {
            return Err(state_query_error(status, stderr));
        }
        return Ok(false);
    }
    let state = String::from_utf8_lossy(stdout);
    let trimmed = state.trim();
    if trimmed.is_empty() {
        return Err(std::io::Error::other(
            "the platform's process-state query returned no state",
        ));
    }
    Ok(process_state_is_active(trimmed))
}

/// The diagnostic for a failed process-state query.
#[cfg(all(unix, not(target_os = "linux")))]
fn state_query_error(status: std::process::ExitStatus, stderr: &[u8]) -> std::io::Error {
    std::io::Error::other(format!(
        "process-state query failed with status {status}: {}",
        String::from_utf8_lossy(stderr).trim(),
    ))
}

/// Whether a `ps` state describes a process that is still able to run.
#[cfg(all(unix, not(target_os = "linux")))]
fn process_state_is_active(state: &str) -> bool {
    !matches!(state.chars().next(), Some('Z' | 'X') | None)
}

/// A zombie or fully exited process is not active.
#[cfg(all(unix, not(target_os = "linux")))]
#[rstest]
#[case("S", true)]
#[case("Z+", false)]
#[case("X", false)]
#[case("", false)]
fn process_state_check_classifies_states(#[case] state: &str, #[case] expected: bool) {
    assert_eq!(
        process_state_is_active(state),
        expected,
        "state {state:?} should classify as active={expected}",
    );
}

/// A successful query reports the state it observed.
#[test]
#[cfg(all(unix, not(target_os = "linux")))]
fn a_successful_query_reports_its_state() {
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;

    let success = ExitStatus::from_raw(0);
    assert!(
        classify_state_output(success, b"S\n", b"").expect("a live state should parse"),
        "a running state should classify as active",
    );
    assert!(
        !classify_state_output(success, b"Z+\n", b"").expect("a zombie state should parse"),
        "a zombie state should classify as inactive",
    );
}

/// A successful query with no state is an error, not termination.
#[test]
#[cfg(all(unix, not(target_os = "linux")))]
fn a_successful_query_without_state_is_an_error() {
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;

    assert!(
        classify_state_output(ExitStatus::from_raw(0), b"   \n", b"").is_err(),
        "an empty successful query cannot establish termination",
    );
}

/// A no-match query reports absence rather than a query failure.
#[test]
#[cfg(all(unix, not(target_os = "linux")))]
fn a_no_match_query_reports_absence() {
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;

    // Exit code 1, the established no-match result.
    let no_match = ExitStatus::from_raw(1 << 8);
    assert!(
        !classify_state_output(no_match, b"", b"").expect("a no-match query should be absence"),
        "a no-match query should classify as inactive",
    );
}

/// A silent exit other than the established no-match code is an error.
#[test]
#[cfg(all(unix, not(target_os = "linux")))]
fn a_silent_non_match_failure_is_an_error() {
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;

    let failed = ExitStatus::from_raw(2 << 8);
    assert!(
        classify_state_output(failed, b"", b"").is_err(),
        "only exit code 1 with no output establishes absence",
    );
}

/// A failed query with a diagnostic is an error, not termination.
#[test]
#[cfg(all(unix, not(target_os = "linux")))]
fn a_failed_query_with_a_diagnostic_is_an_error() {
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;

    let failed = ExitStatus::from_raw(1 << 8);
    assert!(
        classify_state_output(failed, b"", b"ps: illegal option").is_err(),
        "a query error must not be reported as confirmed termination",
    );
}

/// A signal-terminated query is an error, even without output.
#[test]
#[cfg(all(unix, not(target_os = "linux")))]
fn a_signal_terminated_query_is_an_error() {
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;

    // Signal 9, with no exit code: an interrupted query, not a no-match.
    let signalled = ExitStatus::from_raw(9);
    assert!(
        classify_state_output(signalled, b"", b"").is_err(),
        "a signal-terminated query must not be reported as termination",
    );
}

/// Whether `process_id` still names a running process.
///
/// Returns `Ok(true)` while a zero-time wait reports the process as running,
/// and `Ok(false)` once the process object is signalled or the identifier is
/// unknown. Returns an error when the process cannot be opened or waited on.
#[cfg(windows)]
pub(super) fn process_is_active(process_id: u32) -> std::io::Result<bool> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows::Win32::Foundation::ERROR_INVALID_PARAMETER;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    use windows::core::HRESULT;

    // SAFETY: the process query is limited to the test-owned probe PID.
    let raw_process = match unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            false,
            process_id,
        )
    } {
        Ok(raw_process) => raw_process,
        Err(error) if error.code() == HRESULT::from_win32(ERROR_INVALID_PARAMETER.0) => {
            return Ok(false);
        }
        Err(error) => return Err(std::io::Error::other(error.to_string())),
    };
    // SAFETY: OpenProcess returned an owned process handle.
    let process_handle = unsafe { OwnedHandle::from_raw_handle(raw_process.0.cast()) };
    // SAFETY: the handle remains valid and a zero timeout never blocks.
    let state = unsafe {
        WaitForSingleObject(
            windows::Win32::Foundation::HANDLE(process_handle.as_raw_handle().cast()),
            0,
        )
    };
    let wait_error = std::io::Error::last_os_error();
    classify_wait_result(state, wait_error)
}

/// Classify one zero-time process wait result.
///
/// A timeout means the process is still running, a signalled object means it
/// has exited, and a failed wait is an error rather than either outcome.
#[cfg(windows)]
fn classify_wait_result(
    state: windows::Win32::Foundation::WAIT_EVENT,
    wait_error: std::io::Error,
) -> std::io::Result<bool> {
    use windows::Win32::Foundation::{WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT};

    if state == WAIT_TIMEOUT {
        Ok(true)
    } else if state == WAIT_OBJECT_0 {
        Ok(false)
    } else if state == WAIT_FAILED {
        Err(wait_error)
    } else {
        Err(std::io::Error::other(format!(
            "unexpected process wait result: {}",
            state.0
        )))
    }
}

/// A timed-out wait reports a running process.
#[test]
#[cfg(windows)]
fn a_timed_out_wait_is_active() {
    use windows::Win32::Foundation::WAIT_TIMEOUT;

    let active = classify_wait_result(WAIT_TIMEOUT, std::io::Error::other("unused"))
        .expect("a timeout should classify as active");
    assert!(active, "a timeout should mean the process is running");
}

/// A signalled wait reports an exited process.
#[test]
#[cfg(windows)]
fn a_signalled_wait_is_inactive() {
    use windows::Win32::Foundation::WAIT_OBJECT_0;

    let active = classify_wait_result(WAIT_OBJECT_0, std::io::Error::other("unused"))
        .expect("a signalled object should classify as inactive");
    assert!(!active, "a signalled object should mean the process exited");
}

/// A failed wait is an error, not an inactive process.
#[test]
#[cfg(windows)]
fn a_failed_wait_is_an_error() {
    use windows::Win32::Foundation::WAIT_FAILED;

    assert!(
        classify_wait_result(WAIT_FAILED, std::io::Error::other("wait failed")).is_err(),
        "a failed wait must not be reported as confirmed termination",
    );
}
