//! Confirming a suspended Windows thread through its control context.
//!
//! `GetThreadContext` only returns a valid context for a suspended thread, so
//! reading the control context after `SuspendThread` synchronizes with the
//! suspension. The Windows SDK declares `CONTEXT` with `DECLSPEC_ALIGN(16)`
//! and the API requires that alignment on x64, while the `windows` crate
//! generates the layout without the alignment attribute. A stack value of the
//! generated type can therefore sit at an 8-byte-aligned address and make the
//! call fail. [`AlignedContext`] restores the SDK's alignment requirement
//! before the pointer reaches the API.

use super::{as_handle, windows_api_error};
use std::io;
use std::os::windows::io::OwnedHandle;
#[cfg(target_arch = "x86_64")]
use windows::Win32::System::Diagnostics::Debug::CONTEXT_CONTROL_AMD64 as CONTEXT_CONTROL;
#[cfg(target_arch = "aarch64")]
use windows::Win32::System::Diagnostics::Debug::CONTEXT_CONTROL_ARM64 as CONTEXT_CONTROL;
#[cfg(target_arch = "x86")]
use windows::Win32::System::Diagnostics::Debug::CONTEXT_CONTROL_X86 as CONTEXT_CONTROL;
use windows::Win32::System::Diagnostics::Debug::{CONTEXT, GetThreadContext};

/// Storage that guarantees the `CONTEXT` alignment the Windows SDK requires.
///
/// The generated `CONTEXT` has only the alignment of its widest field on some
/// targets; wrapping it in an over-aligned struct makes every value, including
/// a stack local, satisfy the API's alignment requirement.
#[repr(C, align(16))]
struct AlignedContext(CONTEXT);

/// Confirm that a suspended thread's control context is readable.
///
/// # Errors
///
/// Returns the Windows error when `GetThreadContext` refuses the handle, for
/// example because the thread is not suspended or has exited.
#[expect(
    unsafe_code,
    reason = "#467: confirm_thread_stopped requires native platform calls with no safe binding in the current dependencies"
)]
pub(super) fn confirm_thread_stopped(thread: &OwnedHandle) -> io::Result<()> {
    let mut context = AlignedContext(CONTEXT {
        ContextFlags: CONTEXT_CONTROL,
        ..CONTEXT::default()
    });
    // SAFETY: the handle names a suspended thread and remains valid for the
    // duration of the call; `context.0` is initialized writable storage
    // aligned to the requirement `GetThreadContext` places on `CONTEXT`.
    unsafe { GetThreadContext(as_handle(thread), &raw mut context.0) }
        .map_err(|error| windows_api_error(&error))
}

#[cfg(test)]
mod tests {
    //! The wrapper must supply the alignment the generated `CONTEXT` lacks.

    use super::AlignedContext;
    use std::mem::align_of;

    /// The alignment `GetThreadContext` requires for its `CONTEXT` buffer.
    const REQUIRED_ALIGNMENT: usize = 16;

    #[test]
    fn aligned_context_meets_the_api_alignment() {
        assert!(
            align_of::<AlignedContext>() >= REQUIRED_ALIGNMENT,
            "GetThreadContext needs {REQUIRED_ALIGNMENT}-byte alignment, \
             but AlignedContext has alignment {}",
            align_of::<AlignedContext>(),
        );
    }
}
