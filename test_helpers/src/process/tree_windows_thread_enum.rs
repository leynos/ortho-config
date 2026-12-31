//! Enumerating Windows threads for supervisor-tree teardown.
//!
//! The teardown suspends and later resumes every thread of the supervised
//! root. This module owns the Toolhelp snapshot walk over those threads and
//! the thread identifier shared with the suspension logic, so the suspension
//! module can stay focused on confirmation and retry.

use super::control::ProcessId;
use super::threads::{ThreadSuspension, apply_thread_suspension, open_root_thread};
use super::{as_handle, windows_api_error};
use std::io;
use std::mem::size_of;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use windows::Win32::Foundation::ERROR_NO_MORE_FILES;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::core::HRESULT;

/// A Windows thread identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ThreadId(u32);

impl ThreadId {
    /// Wrap a raw thread identifier.
    const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// The raw identifier the Windows API expects.
    pub(super) const fn raw(self) -> u32 {
        self.0
    }
}

/// Run `action` for every thread owned by `process_id`.
///
/// Returns whether at least one thread was found. A snapshot with no threads
/// at all is the established no-match result.
#[expect(
    unsafe_code,
    reason = "#467: for_each_thread requires native platform calls with no safe binding in the current dependencies"
)]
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

/// Resume one enumerated thread that still belongs to `owner`.
fn resume_thread(thread_id: ThreadId, owner: ProcessId) -> io::Result<()> {
    let Some(thread) = open_root_thread(thread_id, owner)? else {
        return Ok(());
    };
    apply_thread_suspension(&thread.handle, ThreadSuspension::Resume)
}

/// Whether the Toolhelp thread enumeration reached its end.
fn is_no_more_threads(error: &windows::core::Error) -> bool {
    error.code() == HRESULT::from_win32(ERROR_NO_MORE_FILES.0)
}
