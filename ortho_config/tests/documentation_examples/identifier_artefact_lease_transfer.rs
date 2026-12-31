//! One-shot transfer of a helper's independently acquired target lease.
//!
//! The child cannot launch a writer until the parent acknowledges ownership.
//! Both ends use the same deadlines as the existing contention protocol.

use super::super::{FixtureCargo, LeaseSource};
use super::TargetLease;
use crate::identifier_artefact_lease_support::{Helper, POLL_INTERVAL, wait_for_marker};
use anyhow::{Context, Result, ensure};
use cap_std::fs::Dir;
use std::path::Path;
use std::time::Instant;

/// Parent endpoint of the private, single-message transfer channel.
pub(crate) struct Receiver(platform::Channel);

/// Start an independent leaseholder with a channel instead of an inherited lock.
pub(crate) fn spawn(name: &str, scratch: &Path) -> Result<(Helper, Receiver)> {
    let (channel, input) = platform::pair().context("create the lease transfer channel")?;
    let helper = Helper::spawn_for_with_stdin(name, scratch, Some(input))?;
    Ok((helper, Receiver(channel)))
}

/// Start a helper whose root observation is inverted so any teardown fails.
///
/// The inverted observation affects only this helper's root handle. The
/// teardown's termination still reaches the whole tree, so the helper and any
/// descendant it started are stopped; only the exit-status confirmation is
/// denied, which is the unconfirmed failure the drop backstop must retain the
/// transferred lease for.
#[cfg(windows)]
pub(crate) fn spawn_with_unconfirmable_root(
    name: &str,
    scratch: &Path,
) -> Result<(Helper, Receiver)> {
    let (channel, input) =
        platform::pair().context("create the lease transfer channel for the inverted root")?;
    let helper = Helper::spawn_for_with_inverted_stdin(name, scratch, input)?;
    Ok((helper, Receiver(channel)))
}

impl Receiver {
    /// Attach the duplicate to the teardown handles before allowing a build.
    pub(crate) fn retain(
        self,
        helper: &mut Helper,
        scratch: &Dir,
        deadline: Instant,
    ) -> Result<()> {
        wait_for_marker(
            helper,
            scratch,
            "lease-sent",
            deadline.saturating_duration_since(Instant::now()),
        )?;
        let handles = helper.handles_mut()?;
        ensure!(
            handles.transferred.is_none(),
            "the helper already transferred a lease"
        );
        let file = platform::receive(self.0, handles.child.inner_child())
            .context("receive the helper's target lease")?;
        handles.transferred = Some(TargetLease { file });
        scratch
            .write("lease-retained", b"")
            .context("acknowledge parent lease ownership")
    }
}

/// Only a helper that acquired its own lease can initiate this handoff.
pub(crate) fn send(cargo: &FixtureCargo, scratch: &Dir, deadline: Instant) -> Result<()> {
    let LeaseSource::Held(lease) = &cargo.lease else {
        anyhow::bail!("the contention helper must acquire its own lease");
    };
    offer(lease, scratch, deadline)
}

/// Hold the source open until the receiver has installed its duplicate.
fn offer(lease: &TargetLease, scratch: &Dir, deadline: Instant) -> Result<()> {
    platform::send(&lease.file).context("send the acquired lease")?;
    scratch
        .write("lease-sent", b"")
        .context("announce the lease transfer")?;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        ensure!(!remaining.is_zero(), "parent did not acknowledge the lease");
        match scratch.metadata("lease-retained") {
            Ok(_) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                std::thread::sleep(POLL_INTERVAL.min(remaining));
            }
            Err(error) => return Err(error).context("read the lease acknowledgement"),
        }
    }
}

#[cfg(unix)]
mod platform {
    //! Send one descriptor over an inherited datagram socket.
    use super::super::File;
    use anyhow::{Context, Result, ensure};
    use rustix::net::{
        RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
        SendAncillaryMessage, SendFlags, recvmsg, sendmsg,
    };
    use std::io::{IoSlice, IoSliceMut};
    use std::mem::MaybeUninit;
    use std::os::fd::{AsFd, OwnedFd};
    use std::process::{Child, Stdio};

    /// The receiving socket never waits on a missing or malformed message.
    pub(super) type Channel = std::os::unix::net::UnixDatagram;

    /// Give the child only the sending endpoint on standard input.
    pub(super) fn pair() -> Result<(Channel, Stdio)> {
        let (reader, writer) = Channel::pair()?;
        reader.set_nonblocking(true)?;
        writer.set_nonblocking(true)?;
        Ok((reader, Stdio::from(OwnedFd::from(writer))))
    }

    /// Pass the same open file description that owns the lock.
    pub(super) fn send(file: &File) -> Result<()> {
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let rights = [file.as_fd()];
        let mut control = SendAncillaryBuffer::new(&mut space);
        ensure!(
            control.push(SendAncillaryMessage::ScmRights(&rights)),
            "lease ancillary buffer is too small"
        );
        let sent = sendmsg(
            std::io::stdin(),
            &[IoSlice::new(b"L")],
            &mut control,
            SendFlags::empty(),
        )?;
        ensure!(sent == 1, "short lease message");
        Ok(())
    }

    /// Require one complete control message and close unexpected descriptors.
    pub(super) fn receive(socket: Channel, _child: &Child) -> Result<File> {
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut control = RecvAncillaryBuffer::new(&mut space);
        let mut tag = [0; 2];
        #[cfg(any(target_os = "linux", target_os = "android", target_os = "freebsd"))]
        let flags = RecvFlags::CMSG_CLOEXEC;
        #[cfg(not(any(target_os = "linux", target_os = "android", target_os = "freebsd")))]
        let flags = RecvFlags::empty();
        let message = recvmsg(
            socket,
            &mut [IoSliceMut::new(&mut tag)],
            &mut control,
            flags,
        )?;
        ensure!(
            message.bytes == 1
                && tag == [b'L', 0]
                && !message.flags.contains(rustix::net::ReturnFlags::CTRUNC),
            "invalid lease message"
        );
        let mut messages = control.drain();
        let Some(RecvAncillaryMessage::ScmRights(mut rights)) = messages.next() else {
            anyhow::bail!("lease descriptor missing")
        };
        let descriptor = rights.next().context("empty lease descriptor message")?;
        ensure!(
            rights.next().is_none() && messages.next().is_none(),
            "unexpected additional lease handles"
        );
        rustix::io::fcntl_setfd(&descriptor, rustix::io::FdFlags::CLOEXEC)?;
        Ok(File::from(descriptor))
    }
}

#[cfg(windows)]
mod platform {
    //! Only the parent duplicates the handle, using the supervised child's
    //! process handle. Never adopt a handle number supplied by another process.
    use super::super::File;
    use anyhow::{Result, ensure};
    use std::io::{PipeReader, Read, Write};
    use std::os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle};
    use std::process::{Child, Stdio};
    use windows::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE};
    use windows::Win32::System::{Pipes::PeekNamedPipe, Threading::GetCurrentProcess};

    /// A private channel for one child-local handle value.
    pub(super) type Channel = PipeReader;

    /// The helper uses the inherited standard-input slot for the write end.
    pub(super) fn pair() -> Result<(Channel, Stdio)> {
        let (reader, writer) = std::io::pipe()?;
        Ok((reader, writer.into()))
    }

    /// The waiting helper keeps the source handle live until acknowledgement.
    pub(super) fn send(file: &File) -> Result<()> {
        let mut channel = File::from(std::io::stdin().as_handle().try_clone_to_owned()?);
        let frame = format!("{:016x}", file.as_raw_handle().addr());
        channel.write_all(frame.as_bytes())?;
        Ok(())
    }

    /// Read only a complete frame, even when the helper dies mid-transfer.
    #[expect(
        unsafe_code,
        reason = "Win32 requires raw process handles to duplicate the supervised child's lease"
    )]
    pub(super) fn receive(mut channel: Channel, child: &Child) -> Result<File> {
        let mut available = 0;
        // SAFETY: the reader owns the pipe and the output slot is live.
        unsafe {
            PeekNamedPipe(
                HANDLE(channel.as_raw_handle()),
                None,
                0,
                None,
                Some(&raw mut available),
                None,
            )
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        }
        let mut bytes = [0; 16];
        ensure!(
            usize::try_from(available)? == bytes.len(),
            "invalid lease handle frame"
        );
        channel.read_exact(&mut bytes)?;
        let value = usize::from_str_radix(std::str::from_utf8(&bytes)?, 16)?;
        let source = HANDLE(std::ptr::without_provenance_mut(value));
        let mut duplicate = HANDLE::default();
        // SAFETY: the child process handle is borrowed from the supervisor.
        // The kernel resolves the source only in that process's handle table.
        unsafe {
            DuplicateHandle(
                HANDLE(child.as_raw_handle()),
                source,
                GetCurrentProcess(),
                &raw mut duplicate,
                0,
                false,
                DUPLICATE_SAME_ACCESS,
            )
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        }
        // SAFETY: a successful duplication creates one new local owned handle.
        Ok(File::from(unsafe {
            OwnedHandle::from_raw_handle(duplicate.0)
        }))
    }
}

#[cfg(test)]
mod tests {
    //! Prove that exclusion survives loss of the source handle alone.
    use super::{Receiver, offer, spawn};
    use crate::identifier_artefact_e2e_support::{acquire, is_lease_busy};
    use crate::identifier_artefact_lease_support::{
        HELPER_STARTUP, Helper, REFUSAL_WINDOW, TeardownLeaks, required_scratch,
        required_scratch_path, wait_for_marker,
    };
    use anyhow::{Result, ensure};
    use cap_std::{ambient_authority, fs::Dir};
    use rstest::rstest;
    use std::time::Instant;
    use tempfile::TempDir;

    /// Re-enter the actual transfer protocol without building the fixture.
    #[test]
    #[ignore = "driven by transferred_lease_follows_teardown"]
    fn transfer_helper() -> Result<()> {
        let scratch = required_scratch()?;
        let deadline = Instant::now() + HELPER_STARTUP;
        let lease = acquire(&required_scratch_path()?.join("target"), deadline)?;
        offer(&lease, &scratch, deadline)?;
        drop(lease);
        scratch.write("source-closed", b"")?;
        if scratch.try_exists("interrupt")? {
            std::thread::park_timeout(deadline.saturating_duration_since(Instant::now()));
            anyhow::bail!("parent did not terminate the transfer helper");
        }
        Ok(())
    }

    /// A successful finish releases the duplicate. A failed one returns it.
    #[rstest]
    #[case::normal(false)]
    #[case::unconfirmed(true)]
    fn transferred_lease_follows_teardown(#[case] interrupt: bool) -> Result<()> {
        let root = TempDir::new()?;
        let target = root.path().join("target");
        let scratch = Dir::open_ambient_dir(root.path(), ambient_authority())?;
        if interrupt {
            scratch.write("interrupt", b"")?;
        }
        let deadline = Instant::now() + HELPER_STARTUP;
        let (mut helper, receiver) = spawn(
            "identifier_artefact_e2e_support::lease::transfer::tests::transfer_helper",
            root.path(),
        )?;
        receiver.retain(&mut helper, &scratch, deadline)?;
        if interrupt {
            wait_for_marker(
                &mut helper,
                &scratch,
                "source-closed",
                deadline.saturating_duration_since(Instant::now()),
            )?;
            helper.kill_alone()?;
            let failed = helper
                .finish()
                .err()
                .ok_or_else(|| anyhow::anyhow!("reaped helper unexpectedly confirmed"))?;
            check_exclusion(&target)?;
            drop(failed.retained);
        } else {
            let status =
                helper.wait_for_exit(deadline.saturating_duration_since(Instant::now()))?;
            ensure!(status.success(), "transfer helper failed: {status}");
            check_exclusion(&target)?;
            helper.finish().map_err(|failure| failure.error)?;
        }
        let _replacement = acquire(&target, deadline)?;
        Ok(())
    }

    /// A failed drop after the source handle closed keeps the duplicate held.
    ///
    /// The contention regression relies on `Helper::drop` rather than
    /// `Helper::finish`. The helper's source handle is gone before the drop,
    /// so only the helper's `HelperHandles` keeps the target held. Forcing
    /// the drop-time teardown to fail proves the drop backstop leaks the
    /// transferred duplicate instead of releasing it with the rest of the
    /// handles.
    #[test]
    fn dropping_a_transferred_lease_after_a_failed_teardown_keeps_it_held() -> Result<()> {
        let root = TempDir::new()?;
        let target = root.path().join("target");
        let scratch = Dir::open_ambient_dir(root.path(), ambient_authority())?;
        let deadline = Instant::now() + HELPER_STARTUP;
        scratch.write("interrupt", b"")?;
        let (mut helper, receiver) = spawn_unconfirmable(
            "identifier_artefact_e2e_support::lease::transfer::tests::transfer_helper",
            root.path(),
        )?;
        receiver.retain(&mut helper, &scratch, deadline)?;
        wait_for_marker(
            &mut helper,
            &scratch,
            "source-closed",
            deadline.saturating_duration_since(Instant::now()),
        )?;
        // Unix reaps the root first, which leaves the drop backstop unable to
        // confirm the tree. Windows hides the root's exit status instead, so
        // the drop backstop's own Job Object termination cannot confirm it; a
        // pre-kill there would drain the job and confirm it before the drop.
        #[cfg(unix)]
        helper.kill_alone()?;
        let leaks = TeardownLeaks::new();
        helper.report_leaks_to(leaks.clone());
        drop(helper);
        ensure!(
            leaks.count() == 1,
            "an unconfirmed dropped helper must record one leaked handle: {}",
            leaks.count()
        );
        check_exclusion(&target)?;
        Ok(())
    }

    /// Start a helper whose drop-time teardown cannot confirm the tree.
    #[cfg(unix)]
    fn spawn_unconfirmable(name: &str, scratch: &std::path::Path) -> Result<(Helper, Receiver)> {
        // The Unix drop-time test kills the helper first; the supervisor
        // refuses to confirm a reaped root, so the drop backstop takes the
        // unconfirmed path.
        spawn(name, scratch)
    }

    /// Start a helper whose drop-time teardown cannot confirm the tree.
    #[cfg(windows)]
    fn spawn_unconfirmable(name: &str, scratch: &std::path::Path) -> Result<(Helper, Receiver)> {
        super::spawn_with_unconfirmable_root(name, scratch)
    }

    /// Require a genuine lock refusal rather than an unrelated I/O error.
    fn check_exclusion(target: &std::path::Path) -> Result<()> {
        let attempt = acquire(target, Instant::now() + REFUSAL_WINDOW);
        ensure!(
            attempt.as_ref().is_err_and(is_lease_busy),
            "the parent duplicate must exclude replacement"
        );
        Ok(())
    }
}
