//! Live regressions for Windows Job Object ownership.
//!
//! Closing the last handle to a job created with
//! `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` must terminate every process in the
//! job and its nested child jobs. The probe below starts a nested child, and
//! that child assigns itself to a private second job, so the regression covers
//! a process in a nested job rather than only a plain descendant.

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

/// The marker the root probe prints before its nested PID.
const NESTED_PID_MARKER: &str = "LEASE_NESTED_JOB_PID=";

/// The marker the sleeper prints once it has joined a nested job.
const NESTED_JOB_READY: &str = "LEASE_NESTED_JOB_READY";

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

/// A supervised root that waits for its nested child to join a child job.
///
/// The PID is reported only after the sleeper acknowledges that its private
/// job exists. Otherwise the parent could close both job handles before the
/// sleeper reaches `create_nested_job`, and the regression would pass without
/// ever exercising a nested job.
#[test]
#[ignore = "executed as a supervised root by the kill-on-close regression"]
fn job_root_probe() {
    let executable = std::env::current_exe().expect("the probe should have a path");
    let mut nested = Command::new(executable)
        .args(["--ignored", "--exact", "--quiet", NESTED_PROBE])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the nested sleeper should start");
    let nested_stdout = nested
        .stdout
        .take()
        .expect("the sleeper should have captured stdout");
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(nested_stdout);
        let ready = read_marked_line(&mut reader, NESTED_JOB_READY).map(|_marked| ());
        let _send_result = sender.send(ready);
    });
    receiver
        .recv_timeout(BOUND)
        .expect("the sleeper should report its nested job before the bound")
        .expect("the sleeper's readiness line should be readable");
    let standard_output = io::stdout();
    let mut output = standard_output.lock();
    writeln!(output, "{NESTED_PID_MARKER}{}", nested.id())
        .expect("the nested PID should be reported");
    output
        .flush()
        .expect("the nested PID should reach the parent");
    drop(nested);
    std::thread::sleep(Duration::from_secs(60));
}

/// A nested process that assigns itself to a private child Job Object.
#[test]
#[ignore = "executed as a nested job member by the kill-on-close regression"]
fn job_sleeper_probe() {
    // The parent's wrapper put this process in the outer job. Assigning it to
    // a private second job nests that job under the outer one on Windows 8 and
    // later, so terminating the outer job must terminate this process even
    // though it now also belongs to the inner job.
    let _nested_job = create_nested_job().expect("the sleeper should join a nested job");
    let standard_output = io::stdout();
    let mut output = standard_output.lock();
    writeln!(output, "{NESTED_JOB_READY}").expect("the nested job readiness should be reported");
    output
        .flush()
        .expect("the nested job readiness should reach the root");
    drop(output);
    std::thread::sleep(Duration::from_secs(60));
}

/// Read lines until one starts with `marker`, returning the remainder.
///
/// The test harness writes its own header lines, so the reader skips until the
/// marker rather than assuming the first line carries the value.
fn read_marked_line(reader: &mut impl BufRead, marker: &str) -> io::Result<String> {
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            return Err(io::Error::other(format!(
                "the probe exited before reporting {marker}"
            )));
        }
        if let Some(remainder) = line.trim().strip_prefix(marker) {
            return Ok(remainder.to_owned());
        }
    }
}

/// Read the nested PID from the probe's marked output line.
fn read_nested_pid(reader: &mut impl BufRead) -> io::Result<u32> {
    read_marked_line(reader, NESTED_PID_MARKER)?
        .parse::<u32>()
        .map_err(|error| io::Error::other(error.to_string()))
}

/// Create a private job and assign this process to it.
fn create_nested_job() -> io::Result<OwnedHandle> {
    use windows::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};
    use windows::Win32::System::Threading::GetCurrentProcess;
    use windows::core::PCWSTR;

    // SAFETY: a null name requests a private unnamed Job Object.
    let raw_job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }
        .map_err(|error| io::Error::other(error.to_string()))?;
    // SAFETY: CreateJobObjectW returned a valid owned kernel handle.
    let job = unsafe { OwnedHandle::from_raw_handle(raw_job.0.cast()) };
    // SAFETY: the private job and this test process belong to this call.
    unsafe { AssignProcessToJobObject(super::super::as_handle(&job), GetCurrentProcess()) }
        .map_err(|error| io::Error::other(error.to_string()))?;
    Ok(job)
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
        let reported = read_nested_pid(&mut reader);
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

    // The command wrapper, the child wrapper, and the supervisor all share one
    // kernel job handle through an `Arc`. Closing any one of them leaves the
    // job alive; the last owner to drop closes the handle, and that is what
    // triggers `KILL_ON_JOB_CLOSE` for the whole hierarchy.
    drop(child);
    drop(supervisor);
    drop(wrapped);

    wait_until_inactive(root, BOUND).expect("the root should be terminated by the last close");
    wait_until_inactive(nested, BOUND).expect("the nested member should be terminated too");
}

/// A supervisor with no recorded job cannot terminate anything.
#[test]
fn an_unrecorded_job_is_an_error() {
    let mut command = Command::new("cmd");
    command.args(["/C", "exit"]);
    let mut wrapped = process_wrap::std::CommandWrap::from(command);
    let mut child = wrapped.spawn().expect("the probe child should start");
    let supervisor = super::Supervisor::new();
    let error = supervisor
        .terminate(child.as_mut(), Duration::from_secs(5))
        .expect_err("a supervisor without a job cannot terminate a tree");
    assert_eq!(
        error.kind(),
        io::ErrorKind::Other,
        "the failure is an unrecorded-job error: {error}",
    );
    assert!(
        error.to_string().contains("never recorded"),
        "the failure names the missing job: {error}",
    );
    let _kill = child.start_kill();
    let _status = child.try_wait();
}
