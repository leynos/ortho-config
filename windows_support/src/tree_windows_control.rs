//! Shared Windows process identifiers for tree ownership.
//!
//! Job Object queries and thread suspension live in separate modules; this
//! module holds the process identifier both of them use and the only way the
//! tree owner reads a root identifier from a native process handle.

use super::as_handle;
use std::io;
use std::os::windows::io::OwnedHandle;
use windows::Win32::System::Threading::GetProcessId;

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

/// Read the process identifier bound to a retained process handle.
///
/// The identifier comes from the handle duplicated from the spawned child, so
/// a caller-supplied `ChildWrapper` that overrides `id` cannot direct thread
/// resumption or teardown at another process.
#[expect(
    unsafe_code,
    reason = "GetProcessId reads the identifier bound to a borrowed process handle"
)]
pub(super) fn process_id_of(handle: &OwnedHandle) -> io::Result<ProcessId> {
    // SAFETY: the retained handle stays live for the duration of the query.
    let process_id = unsafe { GetProcessId(as_handle(handle)) };
    if process_id == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(ProcessId::new(process_id))
    }
}
