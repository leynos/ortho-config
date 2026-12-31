//! Native pipe observation and transfer from a supervised child's handle table.
//!
//! `lib.rs` re-exports the two public functions here, [`available`] and
//! [`receive_lease`], as the adapter's safe entry points for probe pipes and
//! the lease channel. Both delegate to `boundary.rs` for validation before any
//! native call, so callers cannot reach a malformed frame or an unvalidated
//! handle number. `receive_lease` duplicates only a disk handle from the named
//! child, which keeps the transferred lease confined to the adapter.
use std::io::{self, PipeReader, Read};
use std::os::windows::io::{AsHandle, AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle};
use std::process::Child;
use windows::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{FILE_TYPE_DISK, GetFileType};
use windows::Win32::System::{Pipes::PeekNamedPipe, Threading::GetCurrentProcess};

/// Count readable bytes without consuming them.
///
/// # Errors
/// Returns the pipe error, including a disconnected writer.
///
/// ```
/// use std::os::windows::io::AsHandle;
/// let (reader, _writer) = std::io::pipe()?;
/// assert_eq!(ortho_config_windows_support::available(reader.as_handle())?, 0, "new pipe");
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn available(pipe: BorrowedHandle<'_>) -> io::Result<u32> {
    peek(pipe)
}

/// Preserve the Win32 error so callers can distinguish a broken pipe.
#[expect(unsafe_code, reason = "PeekNamedPipe writes the available byte count")]
fn peek(pipe: BorrowedHandle<'_>) -> io::Result<u32> {
    let mut count = 0;
    // SAFETY: the pipe is borrowed and the output slot lives through the call.
    unsafe {
        PeekNamedPipe(
            HANDLE(pipe.as_raw_handle()),
            None,
            0,
            None,
            Some(&raw mut count),
            None,
        )
    }
    .map_err(|error| {
        if error.code()
            == windows::core::HRESULT::from_win32(windows::Win32::Foundation::ERROR_BROKEN_PIPE.0)
        {
            io::Error::from(io::ErrorKind::BrokenPipe)
        } else {
            crate::tree::windows_api_error(&error)
        }
    })?;
    Ok(count)
}

/// Receive a disk handle on the supervised child's private lease channel.
/// The helper must keep the source open until the parent acknowledges it.
/// The caller must be the sole reader and observe readiness before transfer.
///
/// # Errors
/// Rejects malformed frames, failed duplication and non-disk handles.
///
/// ```no_run
/// # fn transfer(channel: std::io::PipeReader, child: &std::process::Child) -> std::io::Result<()> {
/// let lease = ortho_config_windows_support::receive_lease(channel, child)?;
/// let file = std::fs::File::from(lease);
/// # Ok(())
/// # }
/// ```
pub fn receive_lease(mut channel: PipeReader, child: &Child) -> io::Result<OwnedHandle> {
    let count = available(channel.as_handle())?;
    let mut frame = [0; 16];
    if count != 16 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid lease handle frame",
        ));
    }
    channel.read_exact(&mut frame)?;
    crate::boundary::transfer(&frame, |value| duplicate(child, value), is_disk)
}

/// Only the kernel resolves a validated child-local number into a local handle.
#[expect(
    unsafe_code,
    reason = "DuplicateHandle creates a new owned local handle"
)]
fn duplicate(child: &Child, value: usize) -> io::Result<OwnedHandle> {
    let source = HANDLE(std::ptr::without_provenance_mut(value));
    let mut local = HANDLE::default();
    // SAFETY: the child process is borrowed. The kernel looks up source in
    // that process alone and writes a fresh local handle on success.
    unsafe {
        DuplicateHandle(
            HANDLE(child.as_raw_handle()),
            source,
            GetCurrentProcess(),
            &raw mut local,
            0,
            false,
            DUPLICATE_SAME_ACCESS,
        )
    }
    .map_err(|error| crate::tree::windows_api_error(&error))?;
    // SAFETY: successful duplication transferred unique ownership to us.
    Ok(unsafe { OwnedHandle::from_raw_handle(local.0) })
}

/// A lease must refer to a disk file.
#[expect(unsafe_code, reason = "GetFileType borrows the duplicated handle")]
fn is_disk(handle: &OwnedHandle) -> bool {
    // SAFETY: the duplicate stays live throughout this query.
    unsafe { GetFileType(HANDLE(handle.as_raw_handle())) == FILE_TYPE_DISK }
}

#[cfg(test)]
mod tests {
    //! Check the native error mapping as well as the non-consuming byte count.
    use super::available;
    use std::io::{self, Write};
    use std::os::windows::io::AsHandle;

    #[test]
    fn observe_buffered_data_before_disconnect() {
        use std::io::Read;
        let (mut reader, mut writer) = std::io::pipe().expect("create test pipe");
        assert_eq!(
            available(reader.as_handle()).expect("observe test pipe"),
            0,
            "empty pipe should be pending"
        );
        writer.write_all(b"abc").expect("write test bytes");
        drop(writer);
        assert_eq!(
            available(reader.as_handle()).expect("observe test pipe"),
            3,
            "preserve pending bytes"
        );
        let mut bytes = [0; 3];
        reader.read_exact(&mut bytes).expect("read test bytes");
        assert_eq!(&bytes, b"abc", "peek must leave the bytes readable");
        let error = available(reader.as_handle()).expect_err("writer disconnected");
        assert_eq!(
            error.kind(),
            io::ErrorKind::BrokenPipe,
            "signal end to the drain"
        );
    }
}
