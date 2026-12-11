//! The Windows suspension failure path.
//!
//! A suspension that cannot be confirmed must not terminate the root or close
//! the job. The regression saturates the root's suspend counts, so the
//! teardown's confirmation fails, and then proves the root and its nested
//! member stay alive until the last job owner drops.

use super::{BOUND, ROOT_PROBE, process_is_active, read_nested_pid, wait_until_inactive};
use crate::process::tree::configure;
use std::io::{self, BufReader};
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;
use windows::Win32::Foundation::{ERROR_NO_MORE_FILES, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::SystemServices::MAXIMUM_SUSPEND_COUNT;
use windows::Win32::System::Threading::{OpenThread, SuspendThread, THREAD_SUSPEND_RESUME};
use windows::core::HRESULT;

/// Suspend every thread of `process_id` to the maximum supported count.
///
/// The next suspension request then fails, which lets the regression force an
/// unconfirmable suspension without injecting a fake API.
fn saturate_suspensions(process_id: u32) -> io::Result<()> {
    // SAFETY: the Toolhelp snapshot flags request only the system thread list.
    let raw_snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) }
        .map_err(|error| io::Error::other(error.to_string()))?;
    // SAFETY: the successful snapshot call returned an owned kernel handle.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(raw_snapshot.0.cast()) };
    let mut entry = THREADENTRY32 {
        dwSize: u32::try_from(size_of::<THREADENTRY32>()).map_err(io::Error::other)?,
        ..THREADENTRY32::default()
    };
    // SAFETY: `entry` is writable and its dwSize is initialized as required.
    match unsafe { Thread32First(HANDLE(snapshot.as_raw_handle().cast()), &raw mut entry) } {
        Ok(()) => {}
        Err(error) if error.code() == HRESULT::from_win32(ERROR_NO_MORE_FILES.0) => {
            return Err(io::Error::other("the root probe has no threads to suspend"));
        }
        Err(error) => return Err(io::Error::other(error.to_string())),
    }
    let mut found = false;
    loop {
        if entry.th32OwnerProcessID == process_id {
            saturate_thread(entry.th32ThreadID)?;
            found = true;
        }
        // SAFETY: `entry` remains writable and initialized for each step.
        match unsafe { Thread32Next(HANDLE(snapshot.as_raw_handle().cast()), &raw mut entry) } {
            Ok(()) => {}
            Err(error) if error.code() == HRESULT::from_win32(ERROR_NO_MORE_FILES.0) => break,
            Err(error) => return Err(io::Error::other(error.to_string())),
        }
    }
    if found {
        Ok(())
    } else {
        Err(io::Error::other("the root probe has no threads to suspend"))
    }
}

/// Suspend one thread until its suspend count reaches the maximum.
fn saturate_thread(thread_id: u32) -> io::Result<()> {
    // SAFETY: the handle is used only to suspend the enumerated thread.
    let raw_thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, false, thread_id) }
        .map_err(|error| io::Error::other(error.to_string()))?;
    // SAFETY: OpenThread returned an owned handle to the enumerated thread.
    let thread = unsafe { OwnedHandle::from_raw_handle(raw_thread.0.cast()) };
    loop {
        // SAFETY: the handle remains valid for the selected call.
        let previous = unsafe { SuspendThread(HANDLE(thread.as_raw_handle().cast())) };
        if previous == u32::MAX {
            return Err(io::Error::last_os_error());
        }
        if previous + 1 >= MAXIMUM_SUSPEND_COUNT {
            return Ok(());
        }
    }
}

#[test]
fn a_failed_suspension_keeps_the_root_and_job_alive() {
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
        let _send_result = sender.send(read_nested_pid(&mut reader));
    });
    let nested = receiver
        .recv_timeout(BOUND)
        .expect("the probe should report its nested PID before the bound")
        .expect("the probe should report a numeric nested PID");
    saturate_suspensions(root).expect("the root's threads should reach the suspend limit");

    let suspension_bound = Duration::from_secs(2);
    let error = supervisor
        .terminate(child.as_mut(), suspension_bound)
        .expect_err("a thread at the suspend limit cannot be suspended again");
    assert!(
        !error.to_string().is_empty(),
        "the failed suspension should carry a diagnostic",
    );
    assert!(
        process_is_active(root).expect("the root should be observable"),
        "a failed suspension must not terminate the root",
    );
    assert!(
        process_is_active(nested).expect("the nested member should be observable"),
        "a failed suspension must not terminate the tree",
    );

    drop(child);
    assert!(
        process_is_active(root).expect("the root should be observable"),
        "the supervisor must retain the job after the child wrapper is dropped",
    );
    drop(supervisor);
    assert!(
        process_is_active(root).expect("the root should be observable"),
        "the command wrapper must retain the job until the last owner drops",
    );
    drop(wrapped);
    wait_until_inactive(root, BOUND).expect("the root should be terminated by the last close");
    wait_until_inactive(nested, BOUND).expect("the nested member should be terminated too");
}
