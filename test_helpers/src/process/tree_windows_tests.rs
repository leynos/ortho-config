//! Live regressions for Windows Job Object ownership.
//!
//! Closing the last handle to a job created with
//! `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` must terminate every process in the
//! job and its nested child jobs. The probe below starts a nested child so the
//! regression covers the hierarchy, not only the root.

use super::super::configure;
use std::io::{self, BufRead, BufReader, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{
    ERROR_INVALID_PARAMETER, HANDLE, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};
use windows::core::HRESULT;

/// The bound every wait in this module allows.
const BOUND: Duration = Duration::from_secs(20);

/// The qualified name of the nested sleeper probe.
const NESTED_PROBE: &str = "process::tree::supervisor::tests::job_sleeper_probe";

/// The qualified name of the supervised root probe.
const ROOT_PROBE: &str = "process::tree::supervisor::tests::job_root_probe";

/// Whether `process_id` still names a running process.
fn process_is_active(process_id: u32) -> io::Result<bool> {
    // SAFETY: the query is limited to a process this test started and owns.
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
        Err(error) => return Err(io::Error::other(error.to_string())),
    };
    // SAFETY: OpenProcess returned an owned process handle.
    let process_handle = unsafe { OwnedHandle::from_raw_handle(raw_process.0.cast()) };
    // SAFETY: the handle remains valid and a zero timeout never blocks.
    let state = unsafe { WaitForSingleObject(HANDLE(process_handle.as_raw_handle().cast()), 0) };
    if state == WAIT_TIMEOUT {
        Ok(true)
    } else if state == WAIT_OBJECT_0 {
        Ok(false)
    } else if state == WAIT_FAILED {
        Err(io::Error::last_os_error())
    } else {
        Err(io::Error::other(format!(
            "unexpected process wait result: {}",
            state.0
        )))
    }
}

/// Wait until `process_id` is no longer running, giving up at `limit`.
fn wait_until_inactive(process_id: u32, limit: Duration) -> io::Result<()> {
    let deadline = Instant::now() + limit;
    while process_is_active(process_id)? {
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("process {process_id} was still active after {limit:?}"),
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// A supervised root that reports its nested child and then sleeps.
#[test]
#[ignore = "executed as a supervised root by the kill-on-close regression"]
fn job_root_probe() {
    let executable = std::env::current_exe().expect("the probe should have a path");
    let nested = Command::new(executable)
        .args(["--ignored", "--exact", "--quiet", NESTED_PROBE])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the nested sleeper should start");
    let standard_output = io::stdout();
    let mut output = standard_output.lock();
    writeln!(output, "{}", nested.id()).expect("the nested PID should be reported");
    output
        .flush()
        .expect("the nested PID should reach the parent");
    drop(nested);
    std::thread::sleep(Duration::from_secs(60));
}

/// A nested process that does nothing until its job is terminated.
#[test]
#[ignore = "executed as a nested job member by the kill-on-close regression"]
fn job_sleeper_probe() {
    std::thread::sleep(Duration::from_secs(60));
}

/// Closing the last job handle terminates the whole tree, including nested
/// jobs.
#[test]
fn closing_the_last_job_handle_terminates_the_tree() {
    let executable = std::env::current_exe().expect("the test binary should have a path");
    let mut command = Command::new(executable);
    command
        .args(["--ignored", "--exact", "--quiet", "--nocapture", ROOT_PROBE])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut wrapped = process_wrap::std::CommandWrap::from(command);
    let supervisor = configure(&mut wrapped);
    let mut child = wrapped.spawn().expect("the supervised root should start");
    let root = child.id();
    let stdout = child
        .stdout()
        .take()
        .expect("the root probe should have captured stdout");
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        let reported = reader
            .read_line(&mut line)
            .map_err(io::Error::other)
            .and_then(|_read| {
                line.trim()
                    .parse::<u32>()
                    .map_err(|error| io::Error::other(error.to_string()))
            });
        let _send_result = sender.send(reported);
    });
    let nested = receiver
        .recv_timeout(BOUND)
        .expect("the probe should report its nested PID before the bound")
        .expect("the probe should report a numeric nested PID");
    assert!(
        process_is_active(root).expect("the root should be observable"),
        "the supervised root should be running before the handles close",
    );
    assert!(
        process_is_active(nested).expect("the nested member should be observable"),
        "the nested job member should be running before the handles close",
    );

    // The child wrapper holds one job handle and the supervisor holds a
    // duplicate. Closing the wrapper's handle alone leaves the job alive;
    // closing the supervisor's duplicate is the last close, and that is what
    // triggers `KILL_ON_JOB_CLOSE` for the whole hierarchy.
    drop(child);
    drop(supervisor);

    wait_until_inactive(root, BOUND).expect("the root should be terminated by the last close");
    wait_until_inactive(nested, BOUND).expect("the nested member should be terminated too");
}
