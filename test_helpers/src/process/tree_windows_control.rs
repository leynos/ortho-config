//! Low-level Windows process control for supervisor-tree teardown.
//!
//! The teardown suspends the supervised root before it kills the root's
//! descendants. The suspended root keeps its inherited lease handle open
//! while the job's other processes are terminated and confirmed gone, so a
//! replacement cannot acquire the target until the whole tree is silent.
//!
//! The job's process list is read from its basic accounting class. That list
//! is a snapshot: a process can exit between the query and the termination,
//! and `OpenProcess` then reports the established missing-process error. A
//! process that appears between the last empty check and the final job
//! termination is still inside the job and is killed by that termination.

use super::{as_handle, windows_api_error};
use std::collections::BTreeSet;
use std::io;
use std::mem::{offset_of, size_of};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, FILETIME, WAIT_OBJECT_0,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::JobObjects::{
    IsProcessInJob, JOBOBJECT_BASIC_PROCESS_ID_LIST, JobObjectBasicProcessIdList,
    QueryInformationJobObject,
};
use windows::Win32::System::Threading::{
    GetProcessIdOfThread, GetThreadTimes, OpenProcess, OpenThread,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, ResumeThread,
    SuspendThread, THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME, TerminateProcess,
    WaitForSingleObject,
};
use windows::core::{BOOL, HRESULT};

/// The largest process count one job query reads.
///
/// A supervised test tree is far smaller; exceeding this is reported rather
/// than silently truncating the descendants that must be terminated.
const JOB_PROCESS_CAPACITY: usize = 4096;

/// How often a failed suspension is retried before the deadline.
const SUSPEND_POLL: Duration = Duration::from_millis(10);

/// A Windows process identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ProcessId(u32);

impl ProcessId {
    /// Wrap a raw process identifier.
    pub(super) const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// The raw identifier the Windows API expects.
    pub(super) const fn raw(self) -> u32 {
        self.0
    }
}

/// A Windows thread identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct ThreadId(u32);

impl ThreadId {
    /// Wrap a raw thread identifier.
    const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// The raw identifier the Windows API expects.
    const fn raw(self) -> u32 {
        self.0
    }
}

/// A thread's identity: its ID together with its creation time.
///
/// A thread ID can be reused after its thread exits, so an ID alone is not
/// proof that the thread was suspended.
type ThreadIdentity = (ThreadId, u64);

/// Suspend every thread of `process_id`, including threads created while the
/// suspension is in progress.
///
/// A thread snapshot can become stale: a thread that has not been suspended
/// yet can create another thread after the snapshot. Each round suspends every
/// thread identity not seen before, then takes a fresh snapshot. A round that
/// finds no new identity proves that every existing thread is suspended,
/// because a suspended thread cannot create another. A failed suspension is
/// retried with a fresh snapshot until `deadline`; the identity is forgotten
/// so the retry does not mistake a reused ID for a suspended thread.
pub(super) fn suspend_root_threads(process_id: ProcessId, deadline: Instant) -> io::Result<()> {
    let mut known = BTreeSet::new();
    while next_suspension_step(process_id, &mut known, deadline)? {}
    Ok(())
}

/// Threads opened by one snapshot pass.
struct CollectedThreads {
    /// Newly opened threads not seen in an earlier pass.
    threads: Vec<RootThread>,
    /// Whether any snapshot entry could not be opened or verified.
    skipped: bool,
}

/// Take one suspension step, returning whether another step may be needed.
///
/// A pass that skipped an entry cannot prove suspension is complete: the
/// skipped thread may have created another thread before it exited. Such a
/// pass always takes another snapshot, even when it opened no new thread.
fn next_suspension_step(
    process_id: ProcessId,
    known: &mut BTreeSet<ThreadIdentity>,
    deadline: Instant,
) -> io::Result<bool> {
    let collected = collect_new_threads(process_id, known)?;
    let had_new_threads = !collected.threads.is_empty();
    let suspension_error = suspend_new_threads(collected.threads, known);
    if collected.skipped {
        return retry_or_timeout(
            suspension_error,
            deadline,
            "the supervised root's thread set kept changing",
        );
    }
    if let Some(error) = suspension_error {
        if Instant::now() >= deadline {
            return Err(error);
        }
        sleep_until(deadline);
        return Ok(true);
    }
    Ok(had_new_threads)
}

/// Sleep and ask for another pass, or report a timeout at `deadline`.
fn retry_or_timeout(
    error: Option<io::Error>,
    deadline: Instant,
    context: &str,
) -> io::Result<bool> {
    if Instant::now() >= deadline {
        return Err(error.unwrap_or_else(|| io::Error::new(io::ErrorKind::TimedOut, context)));
    }
    sleep_until(deadline);
    Ok(true)
}

/// An opened root thread and the identity used to track it.
struct RootThread {
    /// The thread's ID and creation time.
    identity: ThreadIdentity,
    /// The retained handle used to verify and suspend the same thread.
    handle: OwnedHandle,
}

/// Suspend the new threads through their already-open handles.
fn suspend_new_threads(
    new_threads: Vec<RootThread>,
    known: &mut BTreeSet<ThreadIdentity>,
) -> Option<io::Error> {
    let failures: Vec<(ThreadIdentity, io::Error)> = new_threads
        .into_iter()
        .filter_map(|thread| {
            suspend_handle(&thread.handle)
                .err()
                .map(|error| (thread.identity, error))
        })
        .collect();
    for (identity, _) in &failures {
        known.remove(identity);
    }
    failures.into_iter().map(|(_, error)| error).next_back()
}

/// Collect root threads not yet in `known`, recording each identity.
fn collect_new_threads(
    process_id: ProcessId,
    known: &mut BTreeSet<ThreadIdentity>,
) -> io::Result<CollectedThreads> {
    let mut threads = Vec::new();
    let mut skipped = false;
    let found = for_each_thread(process_id, |thread_id| {
        let Some(thread) = open_root_thread(thread_id, process_id)? else {
            skipped = true;
            return Ok(());
        };
        if known.insert(thread.identity) {
            threads.push(thread);
        }
        Ok(())
    })?;
    if !found {
        return Err(io::Error::other(
            "the supervised root has no enumerated thread to suspend",
        ));
    }
    Ok(CollectedThreads { threads, skipped })
}

/// Open one enumerated thread and confirm it still belongs to `owner`.
///
/// The creation time and the suspension both use this retained handle, so a
/// thread that exits and whose ID is reused cannot be mistaken for the
/// enumerated thread or suspended in another process.
fn open_root_thread(thread_id: ThreadId, owner: ProcessId) -> io::Result<Option<RootThread>> {
    // SAFETY: OpenThread requests query and suspension rights for one thread.
    let raw_thread = match unsafe {
        OpenThread(
            THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION,
            false,
            thread_id.raw(),
        )
    } {
        Ok(handle) => handle,
        Err(error) if error.code() == HRESULT::from_win32(ERROR_INVALID_PARAMETER.0) => {
            return Ok(None);
        }
        Err(error) => return Err(windows_api_error(&error)),
    };
    // SAFETY: OpenThread returned an owned handle to the enumerated thread.
    let handle = unsafe { OwnedHandle::from_raw_handle(raw_thread.0.cast()) };
    // SAFETY: the handle remains valid for the duration of the query.
    let process_id = unsafe { GetProcessIdOfThread(as_handle(&handle)) };
    if process_id == 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER.0.cast_signed()) {
            return Ok(None);
        }
        return Err(error);
    }
    if process_id != owner.raw() {
        return Ok(None);
    }
    let Some(created) = thread_creation_time(&handle)? else {
        return Ok(None);
    };
    Ok(Some(RootThread {
        identity: (thread_id, created),
        handle,
    }))
}

/// The creation time of an open thread handle.
fn thread_creation_time(thread: &OwnedHandle) -> io::Result<Option<u64>> {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: the handle remains valid for the duration of the query, and
    // every output pointer refers to initialized writable storage.
    match unsafe {
        GetThreadTimes(
            as_handle(thread),
            &raw mut creation,
            &raw mut exit,
            &raw mut kernel,
            &raw mut user,
        )
    } {
        Ok(()) => Ok(Some(filetime_ticks(creation))),
        Err(error) if error.code() == HRESULT::from_win32(ERROR_INVALID_PARAMETER.0) => Ok(None),
        Err(error) => Err(windows_api_error(&error)),
    }
}

/// Suspend one opened thread.
fn suspend_handle(thread: &OwnedHandle) -> io::Result<()> {
    apply_thread_suspension(thread, ThreadSuspension::Suspend)
}

/// Apply a suspension change to one opened thread.
fn apply_thread_suspension(thread: &OwnedHandle, change: ThreadSuspension) -> io::Result<()> {
    let previous_suspend_count = change.apply(thread);
    if previous_suspend_count == u32::MAX {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Convert a `FILETIME` to its 64-bit tick count.
const fn filetime_ticks(time: FILETIME) -> u64 {
    (time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64
}

/// Sleep for one suspension poll without overrunning `deadline`.
fn sleep_until(deadline: Instant) {
    let remaining = deadline.saturating_duration_since(Instant::now());
    std::thread::sleep(SUSPEND_POLL.min(remaining));
}

/// Resume every thread of the suspended root after its spawn.
pub(super) fn resume_root_threads(process_id: ProcessId) -> io::Result<()> {
    if for_each_thread(process_id, |thread_id| resume_thread(thread_id, process_id))? {
        Ok(())
    } else {
        Err(io::Error::other(
            "suspended child has no enumerated thread to resume",
        ))
    }
}

/// Run `action` for every thread owned by `process_id`.
///
/// Returns whether at least one thread was found. A snapshot with no threads
/// at all is the established no-match result.
fn for_each_thread(
    process_id: ProcessId,
    mut action: impl FnMut(ThreadId) -> io::Result<()>,
) -> io::Result<bool> {
    // SAFETY: the Toolhelp snapshot flags request only the system thread list.
    let raw_snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) }
        .map_err(|error| windows_api_error(&error))?;
    // SAFETY: the successful snapshot call returned an owned kernel handle.
    let snapshot_handle = unsafe { OwnedHandle::from_raw_handle(raw_snapshot.0.cast()) };
    let mut entry = THREADENTRY32 {
        dwSize: u32::try_from(size_of::<THREADENTRY32>()).map_err(io::Error::other)?,
        ..THREADENTRY32::default()
    };
    // SAFETY: `entry` is writable and its dwSize is initialized as required.
    match unsafe { Thread32First(as_handle(&snapshot_handle), &raw mut entry) } {
        Ok(()) => {}
        Err(error) if is_no_more_threads(&error) => return Ok(false),
        Err(error) => return Err(windows_api_error(&error)),
    }
    let mut found = false;
    loop {
        if entry.th32OwnerProcessID == process_id.raw() {
            action(ThreadId::new(entry.th32ThreadID))?;
            found = true;
        }
        // SAFETY: `entry` remains writable and initialized for each enumeration step.
        match unsafe { Thread32Next(as_handle(&snapshot_handle), &raw mut entry) } {
            Ok(()) => {}
            Err(error) if is_no_more_threads(&error) => break,
            Err(error) => return Err(windows_api_error(&error)),
        }
    }
    Ok(found)
}

/// The suspension change applied to one enumerated thread.
#[derive(Debug, Clone, Copy)]
enum ThreadSuspension {
    /// Decrement the thread's suspend count.
    Resume,
    /// Increment the thread's suspend count.
    Suspend,
}

impl ThreadSuspension {
    /// Apply this change to `thread`, returning the previous suspend count or
    /// `u32::MAX` on failure.
    fn apply(self, thread: &OwnedHandle) -> u32 {
        // SAFETY: the handle names an enumerated thread and remains valid for
        // the duration of the selected call.
        unsafe {
            match self {
                Self::Resume => ResumeThread(as_handle(thread)),
                Self::Suspend => SuspendThread(as_handle(thread)),
            }
        }
    }
}

/// Resume one enumerated thread that still belongs to `owner`.
fn resume_thread(thread_id: ThreadId, owner: ProcessId) -> io::Result<()> {
    let Some(thread) = open_root_thread(thread_id, owner)? else {
        return Ok(());
    };
    apply_thread_suspension(&thread.handle, ThreadSuspension::Resume)
}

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

fn is_no_more_threads(error: &windows::core::Error) -> bool {
    error.code() == HRESULT::from_win32(ERROR_NO_MORE_FILES.0)
}
