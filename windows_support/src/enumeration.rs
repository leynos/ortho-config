//! Enumerate a snapshot of one process's threads.
//!
//! The Toolhelp snapshot is the only thread source the teardown trusts, so
//! this module wraps it for `tree_windows_threads.rs`, which includes it with
//! `#[path = "enumeration.rs"]` as a private child module. A snapshot that
//! names no thread at all is the established no-match result: the caller then
//! treats the process as having no threads left to suspend rather than as an
//! error.
use super::{ProcessId, ThreadId, as_handle, windows_api_error};
use std::io;
use std::mem::size_of;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use windows::Win32::Foundation::ERROR_NO_MORE_FILES;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::core::HRESULT;
/// Run `action` for every thread owned by `process_id`.
///
/// Returns whether at least one thread was found. A snapshot with no threads
/// at all is the established no-match result.
#[expect(unsafe_code, reason = "Toolhelp fills a caller-owned thread entry")]
pub(super) fn for_each_thread(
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

/// Whether the Toolhelp thread enumeration reached its end.
fn is_no_more_threads(error: &windows::core::Error) -> bool {
    error.code() == HRESULT::from_win32(ERROR_NO_MORE_FILES.0)
}
