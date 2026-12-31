//! Validation and acknowledgement-ordering regressions for the lease transfer.
//!
//! The transfer protocol trusts nothing the helper sends until it has been
//! checked. These cases drive the receive path with malformed messages and
//! with a deliberately delayed acknowledgement, so a removed check or a
//! helper that skipped the acknowledgement fails a test rather than relying
//! on a race.

use super::super::spawn;
use crate::identifier_artefact_lease_support::{HELPER_STARTUP, wait_for_marker};
use anyhow::{Context, Result, ensure};
use cap_std::{ambient_authority, fs::Dir};
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// How long the helper is held without an acknowledgement before the test
/// checks that it has not continued.
const ACKNOWLEDGEMENT_HOLD: Duration = Duration::from_millis(500);

/// The contention helper waits for the parent acknowledgement before continuing.
///
/// The parent waits for `lease-sent`, deliberately defers `retain`, and checks
/// that the helper has not written `source-closed` (its post-acknowledgement
/// step) while the acknowledgement is withheld. Removing the acknowledgement
/// wait in `offer` makes the helper write it immediately and fails this test.
#[test]
fn the_helper_waits_for_the_acknowledgement_before_continuing() -> Result<()> {
    let root = TempDir::new()?;
    let scratch = Dir::open_ambient_dir(root.path(), ambient_authority())?;
    let deadline = Instant::now() + HELPER_STARTUP;
    let (mut helper, receiver) = spawn(
        "identifier_artefact_e2e_support::lease::transfer::tests::transfer_helper",
        root.path(),
    )?;
    wait_for_marker(
        &mut helper,
        &scratch,
        "lease-sent",
        deadline.saturating_duration_since(Instant::now()),
    )?;
    std::thread::sleep(ACKNOWLEDGEMENT_HOLD);
    ensure!(
        !scratch.exists("source-closed"),
        "the helper continued past the transfer before the parent acknowledged it"
    );
    ensure!(
        helper.reap_child_status()?.is_none(),
        "the helper exited before the parent acknowledged the transfer"
    );
    receiver.retain(&mut helper, &scratch, deadline)?;
    let status = helper
        .wait_for_exit(deadline.saturating_duration_since(Instant::now()))
        .context("the transfer helper did not exit after acknowledgement")?;
    ensure!(status.success(), "the transfer helper failed: {status}");
    ensure!(
        scratch.exists("source-closed"),
        "the helper did not continue after the acknowledgement"
    );
    helper.finish().map_err(|failure| failure.error)?;
    Ok(())
}

#[cfg(unix)]
mod unix {
    //! Malformed descriptor messages are refused by the receiver.
    use super::super::super::platform;
    use anyhow::{Context, Result, ensure};
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags, sendmsg};
    use std::io::IoSlice;
    use std::os::fd::AsFd;
    use std::process::{Child, Command};

    /// A trivial child only to satisfy the receiver's child parameter; Unix
    /// ignores it.
    fn idle_child() -> Result<Child> {
        Command::new("true")
            .spawn()
            .context("start the idle child for the receiver")
    }

    /// A kept-open regular file to send as a descriptor.
    struct Descriptor(std::fs::File);

    impl Descriptor {
        fn new() -> Result<Self> {
            Ok(Self(
                std::fs::File::open("/dev/null").context("open the descriptor stand-in")?,
            ))
        }

        fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
            self.0.as_fd()
        }
    }

    /// Build a datagram pair with a nonblocking reader, as the real channel.
    fn pair() -> Result<(platform::Channel, std::os::unix::net::UnixDatagram)> {
        let (reader, writer) = std::os::unix::net::UnixDatagram::pair()?;
        reader.set_nonblocking(true)?;
        writer.set_nonblocking(true)?;
        Ok((reader, writer))
    }

    /// Send `tag` with the supplied descriptors and run the receiver on it.
    fn receive_with(tag: &[u8], rights: &[&Descriptor]) -> Result<()> {
        let child = idle_child()?;
        let (reader, writer) = pair()?;
        let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(2))];
        let mut control = SendAncillaryBuffer::new(&mut space);
        let borrowed: Vec<_> = rights.iter().map(|descriptor| descriptor.as_fd()).collect();
        if !borrowed.is_empty() {
            ensure!(
                control.push(SendAncillaryMessage::ScmRights(&borrowed)),
                "the test ancillary buffer should accept the descriptors"
            );
        }
        sendmsg(
            &writer,
            &[IoSlice::new(tag)],
            &mut control,
            SendFlags::empty(),
        )?;
        let _ = platform::receive(reader, &child)?;
        Ok(())
    }

    /// An empty message is refused before any descriptor is used.
    #[test]
    fn an_empty_message_is_refused() -> Result<()> {
        let error = receive_with(b"", &[]).err().context("empty should fail")?;
        ensure!(
            format!("{error:#}").contains("invalid lease message"),
            "an empty message should be reported as invalid: {error:#}"
        );
        Ok(())
    }

    /// A valid tag without a descriptor is refused.
    #[test]
    fn a_message_without_a_descriptor_is_refused() -> Result<()> {
        let error = receive_with(b"L", &[])
            .err()
            .context("a message with no descriptor should be refused")?;
        ensure!(
            format!("{error:#}").contains("lease descriptor missing"),
            "the missing descriptor should be named: {error:#}"
        );
        Ok(())
    }

    /// A wrong tag with a valid descriptor is refused.
    #[test]
    fn a_wrong_tag_is_refused() -> Result<()> {
        let descriptor = Descriptor::new()?;
        let error = receive_with(b"X", &[&descriptor])
            .err()
            .context("a wrong tag should be refused")?;
        ensure!(
            format!("{error:#}").contains("invalid lease message"),
            "a wrong tag should be reported as invalid: {error:#}"
        );
        Ok(())
    }

    /// A message with two descriptors is refused rather than using one.
    #[test]
    fn a_message_with_extra_descriptors_is_refused() -> Result<()> {
        let first = Descriptor::new()?;
        let second = Descriptor::new()?;
        let error = receive_with(b"L", &[&first, &second])
            .err()
            .context("a message with extra descriptors should be refused")?;
        let text = format!("{error:#}");
        ensure!(
            text.contains("unexpected additional lease handles")
                || text.contains("invalid lease message"),
            "the extra descriptors should be refused: {error:#}"
        );
        Ok(())
    }

    /// A short message is refused even with a valid descriptor.
    #[test]
    fn a_short_message_is_refused() -> Result<()> {
        let descriptor = Descriptor::new()?;
        let error = receive_with(b"LL", &[&descriptor])
            .err()
            .context("a two-byte message should be refused")?;
        ensure!(
            format!("{error:#}").contains("invalid lease message"),
            "a two-byte message should be reported as invalid: {error:#}"
        );
        Ok(())
    }

    /// Silence on the channel is not mistaken for a valid transfer.
    #[test]
    fn an_empty_channel_is_refused() -> Result<()> {
        let child = idle_child()?;
        let (reader, _writer) = pair()?;
        let error = platform::receive(reader, &child)
            .err()
            .context("an empty channel should not produce a lease")?;
        ensure!(
            !format!("{error:#}").is_empty(),
            "an empty channel should report an error"
        );
        Ok(())
    }
}

#[cfg(windows)]
mod windows {
    //! Malformed handle frames are refused before any handle is duplicated.
    use super::super::super::platform;
    use anyhow::{Context, Result, ensure};
    use std::io::Write;
    use std::process::{Child, Command};

    /// A trivial child only to satisfy the receiver's child parameter; the
    /// frame validation fails before the child handle is used.
    fn idle_child() -> Result<Child> {
        Command::new("cmd")
            .args(["/C", "exit"])
            .spawn()
            .context("start the idle child for the receiver")
    }

    /// Send a raw frame to the receiver and return its error.
    fn receive_frame(frame: &[u8]) -> Result<anyhow::Error> {
        let child = idle_child()?;
        let (reader, mut writer) = std::io::pipe()?;
        writer.write_all(frame)?;
        drop(writer);
        let error = platform::receive(reader, &child)
            .err()
            .context("the malformed frame should be refused")?;
        Ok(error)
    }

    /// A frame shorter than the fixed 16-byte handle width is refused.
    #[test]
    fn a_short_frame_is_refused() -> Result<()> {
        let error = receive_frame(b"0")?;
        ensure!(
            format!("{error:#}").contains("invalid lease handle frame"),
            "a short frame should be reported as an invalid handle frame: {error:#}"
        );
        Ok(())
    }

    /// A frame of the right width but non-hexadecimal text is refused.
    #[test]
    fn a_non_hexadecimal_frame_is_refused() -> Result<()> {
        let error = receive_frame(b"zzzzzzzzzzzzzzzz")?;
        ensure!(
            format!("{error:#}").contains("invalid digit found in string")
                || format!("{error:#}").contains("invalid lease handle frame"),
            "a non-hex frame should be refused: {error:#}"
        );
        Ok(())
    }

    /// A frame one byte longer than the handle width is refused.
    #[test]
    fn an_overlong_frame_is_refused() -> Result<()> {
        let error = receive_frame(b"00000000000000000")?;
        ensure!(
            format!("{error:#}").contains("invalid lease handle frame"),
            "an overlong frame should be reported as an invalid handle frame: {error:#}"
        );
        Ok(())
    }
}
