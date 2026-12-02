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
/// Returns `Ok(true)` while the process can still run and write, `Ok(false)`
/// once it has exited, become a zombie, or vanished. Returns an error when the
/// process table cannot be read for a reason other than a vanished entry.
#[cfg(unix)]
pub(super) fn process_is_active(process_id: u32) -> std::io::Result<bool> {
    #[cfg(target_os = "linux")]
    {
        use cap_std::ambient_authority;
        use cap_std::fs_utf8::Dir;

        let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
        let stat_path = format!("{process_id}/stat");
        let stat = match proc_directory.read_to_string(stat_path.as_str()) {
            Ok(stat) => stat,
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound
                    || error.raw_os_error() == Some(nix::libc::ESRCH) =>
            {
                return Ok(false);
            }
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
        Ok(!matches!(state, 'Z' | 'X'))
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
        if !output.status.success() && output.stdout.is_empty() {
            return Ok(false);
        }
        let state = String::from_utf8_lossy(&output.stdout);
        let trimmed = state.trim();
        if trimmed.is_empty() {
            // Some platforms print only whitespace with a successful exit,
            // which cannot establish that the process is gone. Reporting
            // `false` here would let a liveness check pass against a live
            // writer.
            return Err(std::io::Error::other(
                "the platform's process-state query returned no state",
            ));
        }
        Ok(process_state_is_active(trimmed))
    }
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

/// Whether `process_id` still names a running process.
///
/// Returns `Ok(true)` while a zero-time wait reports the process as running,
/// and `Ok(false)` once the process object is signalled or the identifier is
/// unknown. Returns an error when the process cannot be opened or waited on.
#[cfg(windows)]
pub(super) fn process_is_active(process_id: u32) -> std::io::Result<bool> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows::Win32::Foundation::{
        ERROR_INVALID_PARAMETER, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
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
    if state == WAIT_TIMEOUT {
        Ok(true)
    } else if state == WAIT_OBJECT_0 {
        Ok(false)
    } else if state == WAIT_FAILED {
        Err(std::io::Error::last_os_error())
    } else {
        Err(std::io::Error::other(format!(
            "unexpected process wait result: {}",
            state.0
        )))
    }
}
