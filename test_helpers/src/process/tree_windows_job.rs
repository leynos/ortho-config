//! Job Object process-list queries and member termination.
//!
//! The list is read from the job's basic process-ID class and decoded from its
//! counting-prefixed variable-length layout. Termination opens each reported
//! identifier, checks that it still names a member of the same job, and treats
//! a process that exited between the open and the termination request as
//! success. The snapshot can race with exits and new spawns; the caller's
//! subsequent empty-list check and final job termination cover both edges.

use super::control::ProcessId;
use super::{as_handle, windows_api_error};
use std::io;
use std::mem::{offset_of, size_of};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::time::Instant;
use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, ERROR_MORE_DATA, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::System::JobObjects::{
    IsProcessInJob, JOBOBJECT_BASIC_PROCESS_ID_LIST, JobObjectBasicProcessIdList,
    QueryInformationJobObject,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    TerminateProcess, WaitForSingleObject,
};
use windows::core::{BOOL, HRESULT};

/// The largest process count one job query reads.
///
/// A supervised test tree is far smaller; exceeding this is reported rather
/// than silently truncating the descendants that must be terminated.
const JOB_PROCESS_CAPACITY: usize = 4096;

/// The process identifiers currently assigned to `job`.
#[expect(
    unsafe_code,
    reason = "#467: job_process_ids requires native platform calls with no safe binding in the current dependencies"
)]
pub(super) fn job_process_ids(job: &OwnedHandle) -> io::Result<Vec<ProcessId>> {
    let header_size = size_of::<JOBOBJECT_BASIC_PROCESS_ID_LIST>();
    let slot_size = size_of::<usize>();
    let buffer_size = header_size + (JOB_PROCESS_CAPACITY - 1) * slot_size;
    let mut buffer = vec![0u8; buffer_size];
    let information_size = u32::try_from(buffer_size).map_err(io::Error::other)?;
    // SAFETY: `buffer` is writable storage sized for the requested class.
    let queried = unsafe {
        QueryInformationJobObject(
            Some(as_handle(job)),
            JobObjectBasicProcessIdList,
            buffer.as_mut_ptr().cast(),
            information_size,
            None,
        )
    };
    if let Err(error) = queried {
        // A full list is reported with the error code the API uses when the
        // buffer is too small; report that as the capacity diagnostic rather
        // than as a generic API failure.
        if error.code() == HRESULT::from_win32(ERROR_MORE_DATA.0) {
            return Err(io::Error::other(format!(
                "the Job Object listed more than the {JOB_PROCESS_CAPACITY} processes a teardown query can read",
            )));
        }
        return Err(windows_api_error(&error));
    }
    let assigned = read_u32(
        &buffer,
        offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, NumberOfAssignedProcesses),
    )?;
    let listed = read_u32(
        &buffer,
        offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, NumberOfProcessIdsInList),
    )?;
    if assigned as usize > JOB_PROCESS_CAPACITY || listed > assigned {
        return Err(io::Error::other(format!(
            "the Job Object reported {assigned} assigned and {listed} listed processes, \
             more than the {JOB_PROCESS_CAPACITY} a teardown query can read",
        )));
    }
    let list_offset = offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList);
    let mut process_ids = Vec::with_capacity(listed as usize);
    for index in 0..listed as usize {
        let value = read_usize(&buffer, list_offset + index * slot_size)?;
        let raw = u32::try_from(value)
            .map_err(|_| io::Error::other("the Job Object reported an out-of-range process ID"))?;
        process_ids.push(ProcessId::new(raw));
    }
    Ok(process_ids)
}

/// Terminate one job member and wait for its process object to signal.
///
/// The PID came from a job snapshot, so a different process may have reused it
/// by the time it is opened. The retained process handle is checked against
/// the job before termination; a non-member is skipped. Waiting on that same
/// handle after `TerminateProcess` establishes that the process object has
/// exited, rather than relying only on its removal from the job's list. A
/// nested job may already be terminating the member asynchronously, in which
/// case `TerminateProcess` is denied; only a signalled retained handle before
/// the original deadline confirms the exit.
#[expect(
    unsafe_code,
    reason = "#467: terminate_and_wait_process requires native platform calls with no safe binding in the current dependencies"
)]
pub(super) fn terminate_and_wait_process(
    job: &OwnedHandle,
    process_id: ProcessId,
    deadline: Instant,
) -> io::Result<()> {
    let Some(process_handle) = open_job_process(process_id)? else {
        return Ok(());
    };
    if !is_job_member(&process_handle, job)? {
        return Ok(());
    }
    // SAFETY: the handle remains valid for the duration of TerminateProcess.
    let request = unsafe { TerminateProcess(as_handle(&process_handle), 1) };
    confirm_member_exit(request, || wait_for_process_exit(&process_handle, deadline))
}

/// A nested job may already be terminating the member asynchronously.
/// Access denied alone proves nothing. Only a signal on the retained process
/// handle before the original deadline confirms its exit.
fn confirm_member_exit(
    request: windows::core::Result<()>,
    wait: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    match request {
        Ok(()) => wait(),
        Err(error) if error.code() == HRESULT::from_win32(ERROR_ACCESS_DENIED.0) => {
            wait().map_err(|failure| {
                io::Error::new(
                    failure.kind(),
                    format!(
                        "TerminateProcess failed ({error}) and exit was unconfirmed: {failure}"
                    ),
                )
            })
        }
        Err(error) => Err(io::Error::other(format!(
            "TerminateProcess failed: {error}"
        ))),
    }
}

/// Open one job-reported process for termination and waiting.
#[expect(
    unsafe_code,
    reason = "#467: open_job_process requires native platform calls with no safe binding in the current dependencies"
)]
fn open_job_process(process_id: ProcessId) -> io::Result<Option<OwnedHandle>> {
    // SAFETY: OpenProcess requests terminate, query, and wait rights for a PID
    // the job has just reported as its own member.
    match unsafe {
        OpenProcess(
            PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            false,
            process_id.raw(),
        )
    } {
        Ok(raw_process) => {
            // SAFETY: OpenProcess returned an owned handle.
            Ok(Some(unsafe {
                OwnedHandle::from_raw_handle(raw_process.0.cast())
            }))
        }
        Err(error) if error.code() == HRESULT::from_win32(ERROR_INVALID_PARAMETER.0) => Ok(None),
        Err(error) => Err(io::Error::other(format!("OpenProcess failed: {error}"))),
    }
}

/// Wait for a terminated process object to signal within the budget.
#[expect(
    unsafe_code,
    reason = "#467: wait_for_process_exit requires native platform calls with no safe binding in the current dependencies"
)]
fn wait_for_process_exit(process: &OwnedHandle, deadline: Instant) -> io::Result<()> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    // The maximum DWORD is INFINITE, never a valid bound for this wait.
    let timeout_ms = u32::try_from(remaining.as_millis())
        .unwrap_or(u32::MAX - 1)
        .min(u32::MAX - 1);
    // SAFETY: the handle remains valid for the wait.
    let state = unsafe { WaitForSingleObject(as_handle(process), timeout_ms) };
    if state == WAIT_OBJECT_0 {
        Ok(())
    } else if state == WAIT_TIMEOUT {
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "the terminated job member did not signal before the teardown budget expired",
        ))
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Whether the process handle still names a member of `job`.
#[expect(
    unsafe_code,
    reason = "#467: is_job_member requires native platform calls with no safe binding in the current dependencies"
)]
fn is_job_member(process: &OwnedHandle, job: &OwnedHandle) -> io::Result<bool> {
    let mut member = BOOL(0);
    // SAFETY: both handles are valid for the duration of the query and the
    // result pointer is writable.
    unsafe { IsProcessInJob(as_handle(process), Some(as_handle(job)), &raw mut member) }
        .map_err(|error| io::Error::other(format!("IsProcessInJob failed: {error}")))?;
    Ok(member.as_bool())
}

/// Read an initialized `u32` field from the queried buffer.
fn read_u32(buffer: &[u8], offset: usize) -> io::Result<u32> {
    let end = offset
        .checked_add(size_of::<u32>())
        .ok_or_else(|| io::Error::other("the Job Object process-list offset overflowed"))?;
    let bytes: [u8; size_of::<u32>()] = buffer
        .get(offset..end)
        .ok_or_else(|| io::Error::other("the Job Object process-list buffer was truncated"))?
        .try_into()
        .map_err(|_| io::Error::other("the Job Object process-list field was truncated"))?;
    let value = decode_native_endian(bytes);
    u32::try_from(value)
        .map_err(|_| io::Error::other("the Job Object process-list field exceeded u32"))
}

/// Read an initialized `usize` entry from the queried process list.
fn read_usize(buffer: &[u8], offset: usize) -> io::Result<usize> {
    let width = size_of::<usize>();
    let end = offset
        .checked_add(width)
        .ok_or_else(|| io::Error::other("the Job Object process-list offset overflowed"))?;
    let bytes: [u8; size_of::<usize>()] = buffer
        .get(offset..end)
        .ok_or_else(|| io::Error::other("the Job Object process-list buffer was truncated"))?
        .try_into()
        .map_err(|_| io::Error::other("the Job Object process-list entry was truncated"))?;
    Ok(decode_native_endian(bytes))
}

/// Decode an integer from a checked byte slice in the host's byte order.
fn decode_native_endian<const WIDTH: usize>(bytes: [u8; WIDTH]) -> usize {
    if cfg!(target_endian = "little") {
        bytes
            .into_iter()
            .enumerate()
            .fold(0usize, |value, (index, byte)| {
                value | (usize::from(byte) << (index * 8))
            })
    } else {
        bytes
            .into_iter()
            .fold(0usize, |value, byte| (value << 8) | usize::from(byte))
    }
}

#[cfg(test)]
mod tests {
    //! Model the result of terminating a member already exiting with its job.
    use super::{ERROR_ACCESS_DENIED, HRESULT, confirm_member_exit};
    use std::io;

    #[test]
    fn denial_requires_a_confirmed_exit() {
        let denied = || {
            Err(windows::core::Error::from_hresult(HRESULT::from_win32(
                ERROR_ACCESS_DENIED.0,
            )))
        };
        let mut observed = false;
        confirm_member_exit(denied(), || {
            observed = true;
            Ok(())
        })
        .expect("a signalled process has exited");
        assert!(observed, "access denied alone must never confirm an exit");
        let failure = confirm_member_exit(denied(), || Err(io::ErrorKind::TimedOut.into()))
            .expect_err("an unsignalled member must prevent lease release");
        assert_eq!(
            failure.kind(),
            io::ErrorKind::TimedOut,
            "retain the wait failure: {failure}"
        );
    }
}
