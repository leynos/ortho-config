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
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, WAIT_OBJECT_0};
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
pub(super) fn job_process_ids(job: &OwnedHandle) -> io::Result<Vec<ProcessId>> {
    let header_size = size_of::<JOBOBJECT_BASIC_PROCESS_ID_LIST>();
    let slot_size = size_of::<usize>();
    let buffer_size = header_size + (JOB_PROCESS_CAPACITY - 1) * slot_size;
    let mut buffer = vec![0u8; buffer_size];
    let information_size = u32::try_from(buffer_size).map_err(io::Error::other)?;
    // SAFETY: `buffer` is writable storage sized for the requested class.
    unsafe {
        QueryInformationJobObject(
            Some(as_handle(job)),
            JobObjectBasicProcessIdList,
            buffer.as_mut_ptr().cast(),
            information_size,
            None,
        )
    }
    .map_err(|error| windows_api_error(&error))?;
    let assigned = read_u32(
        &buffer,
        offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, NumberOfAssignedProcesses),
    );
    let listed = read_u32(
        &buffer,
        offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, NumberOfProcessIdsInList),
    );
    if assigned as usize > JOB_PROCESS_CAPACITY || listed > assigned {
        return Err(io::Error::other(format!(
            "the Job Object reported {assigned} assigned and {listed} listed processes, \
             more than the {JOB_PROCESS_CAPACITY} a teardown query can read",
        )));
    }
    let list_offset = offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList);
    let mut process_ids = Vec::with_capacity(listed as usize);
    for index in 0..listed as usize {
        let value = read_usize(&buffer, list_offset + index * slot_size);
        let raw = u32::try_from(value)
            .map_err(|_| io::Error::other("the Job Object reported an out-of-range process ID"))?;
        process_ids.push(ProcessId::new(raw));
    }
    Ok(process_ids)
}

/// Terminate one process, treating a process that already exited as success.
///
/// The PID came from a job snapshot, so a different process may have reused it
/// by the time it is opened. The retained process handle is checked against
/// the job before termination; a non-member is skipped. If the process exits
/// after the open but before `TerminateProcess`, the returned handle is
/// already signalled, which is accepted as success.
pub(super) fn terminate_process(job: &OwnedHandle, process_id: ProcessId) -> io::Result<()> {
    // SAFETY: OpenProcess requests terminate and query rights for a PID the
    // job has just reported as its own member.
    let raw_process = match unsafe {
        OpenProcess(
            PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            false,
            process_id.raw(),
        )
    } {
        Ok(handle) => handle,
        Err(error) if error.code() == HRESULT::from_win32(ERROR_INVALID_PARAMETER.0) => {
            return Ok(());
        }
        Err(error) => return Err(windows_api_error(&error)),
    };
    // SAFETY: OpenProcess returned an owned handle to the reported process.
    let process_handle = unsafe { OwnedHandle::from_raw_handle(raw_process.0.cast()) };
    if !is_job_member(&process_handle, job)? {
        return Ok(());
    }
    // SAFETY: the handle remains valid for the duration of TerminateProcess.
    match unsafe { TerminateProcess(as_handle(&process_handle), 1) } {
        Ok(()) => Ok(()),
        Err(error) if error.code() == HRESULT::from_win32(ERROR_ACCESS_DENIED.0) => {
            // The process can exit between the membership check and the
            // termination request; a signalled handle confirms that outcome.
            // SAFETY: the handle remains valid for the zero-time wait.
            if unsafe { WaitForSingleObject(as_handle(&process_handle), 0) } == WAIT_OBJECT_0 {
                Ok(())
            } else {
                Err(windows_api_error(&error))
            }
        }
        Err(error) => Err(windows_api_error(&error)),
    }
}

/// Whether the process handle still names a member of `job`.
fn is_job_member(process: &OwnedHandle, job: &OwnedHandle) -> io::Result<bool> {
    let mut member = BOOL(0);
    // SAFETY: both handles are valid for the duration of the query and the
    // result pointer is writable.
    unsafe { IsProcessInJob(as_handle(process), Some(as_handle(job)), &raw mut member) }
        .map_err(|error| windows_api_error(&error))?;
    Ok(member.as_bool())
}

/// Read an initialized `u32` field from the queried buffer.
const fn read_u32(buffer: &[u8], offset: usize) -> u32 {
    // SAFETY: `offset` names an initialized `u32` field of the queried
    // structure, and the buffer is at least the structure's header size.
    unsafe { buffer.as_ptr().add(offset).cast::<u32>().read_unaligned() }
}

/// Read an initialized `usize` entry from the queried process list.
const fn read_usize(buffer: &[u8], offset: usize) -> usize {
    // SAFETY: `offset` names one initialized process-list entry, and the
    // buffer was sized for the capacity that bounds the list.
    unsafe { buffer.as_ptr().add(offset).cast::<usize>().read_unaligned() }
}
