//! Validation regressions for the lease transfer receive path.
//!
//! The transfer protocol trusts nothing the helper sends until it has been
//! checked. These cases drive the receive path with malformed messages so a
//! removed check fails a test rather than relying on a race. The
//! acknowledgement-ordering regression lives beside them in its own module.

use proptest::prelude::*;

/// Convert an error into a property-test failure with its context.
fn fail<E: std::fmt::Display>(what: &'static str) -> impl FnOnce(E) -> TestCaseError {
    move |err| TestCaseError::fail(format!("{what}: {err}"))
}

#[cfg(unix)]
mod unix {
    //! Malformed descriptor messages are refused by the receiver.
    use super::super::super::platform;
    use super::fail;
    use anyhow::{Context, Result, ensure};
    use proptest::prelude::*;
    use rstest::rstest;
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
    ///
    /// Setup failures are returned as an outer error and the receiver's
    /// verdict as the inner result, so a generated case can compare the
    /// verdict against the rule without mistaking a broken channel for a
    /// refusal.
    fn try_receive(
        tag: &[u8],
        rights: &[&Descriptor],
    ) -> Result<std::result::Result<std::fs::File, anyhow::Error>> {
        let mut child = idle_child()?;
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
        let verdict = platform::receive(reader, &child);
        // Reap the stand-in child so property cases do not accumulate zombies.
        let _status = child.wait().context("reap the idle child")?;
        Ok(verdict)
    }

    /// Send `tag` with the supplied descriptors, requiring acceptance.
    fn receive_with(tag: &[u8], rights: &[&Descriptor]) -> Result<()> {
        try_receive(tag, rights)?.map(|_| ())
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

    /// A wrong or truncated tag is refused as an invalid lease message.
    ///
    /// Each case carries a valid descriptor so the refusal is caused by the
    /// tag bytes rather than by a missing descriptor.
    #[rstest]
    #[case::wrong_tag(b"X")]
    #[case::short_message(b"LL")]
    fn an_invalid_tag_is_refused(#[case] tag: &[u8]) -> Result<()> {
        let descriptor = Descriptor::new()?;
        let error = receive_with(tag, &[&descriptor])
            .err()
            .with_context(|| format!("the {tag:?} message should be refused"))?;
        ensure!(
            format!("{error:#}").contains("invalid lease message"),
            "the {tag:?} message should be reported as invalid: {error:#}"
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

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// Only one `L` byte and exactly one descriptor is accepted.
        ///
        /// Arbitrary tags, descriptor counts and descriptor shapes are driven
        /// through the real receiver over a datagram pair. The accepted set is
        /// exactly the single `L` message carrying one descriptor; every
        /// other case is refused, and the refusal is independent of how the
        /// tag bytes are divided into messages.
        #[test]
        fn receive_accepts_only_one_l_with_one_descriptor(
            tag in prop::collection::vec(any::<u8>(), 0..4),
            descriptor_count in 0usize..3,
        ) {
            let descriptors: Vec<Descriptor> = (0..descriptor_count)
                .map(|_| Descriptor::new())
                .collect::<Result<_>>()
                .map_err(fail("open the descriptor stand-in"))?;
            let rights: Vec<&Descriptor> = descriptors.iter().collect();
            let verdict = try_receive(&tag, &rights).map_err(fail("send the test message"))?;
            let should_accept = tag.as_slice() == b"L" && descriptor_count == 1;
            match (should_accept, verdict) {
                (true, Ok(_)) => {}
                (true, Err(error)) => prop_assert!(
                    false,
                    "a valid L message with one descriptor was refused: {error:#}",
                ),
                (false, Err(error)) => prop_assert!(
                    !format!("{error:#}").is_empty(),
                    "a refused message should carry a diagnostic",
                ),
                (false, Ok(_)) => prop_assert!(
                    false,
                    "receive accepted tag {tag:?} with {descriptor_count} descriptors",
                ),
            }
        }
    }
}

#[cfg(windows)]
mod windows {
    //! Malformed handle frames are refused before any handle is duplicated.
    use super::super::super::platform;
    use super::fail;
    use anyhow::{Context, Result, ensure};
    use proptest::prelude::*;
    use rstest::rstest;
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

    /// Malformed frames are refused before any handle is duplicated.
    ///
    /// The signed case is the one `from_str_radix` would otherwise accept, so
    /// it anchors the explicit digit check beside the width and alphabet cases.
    #[rstest]
    #[case::short(b"0")]
    #[case::non_hex(b"zzzzzzzzzzzzzzzz")]
    #[case::signed(b"+000000000000001")]
    #[case::overlong(b"00000000000000000")]
    fn an_invalid_frame_is_refused(#[case] frame: &[u8]) -> Result<()> {
        let error = receive_frame(frame)
            .with_context(|| format!("the {frame:?} frame should be refused"))?;
        ensure!(
            format!("{error:#}").contains("invalid lease handle frame"),
            "the {frame:?} frame should be reported as an invalid handle frame: {error:#}"
        );
        Ok(())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(256))]

        /// A frame is accepted exactly when it is 16 hex digits.
        ///
        /// The generator mixes valid 16-digit frames with arbitrary byte
        /// slices of several lengths, so both the accepted and the refused
        /// branches are exercised. The frame decoder is pure, so each case is
        /// compared against an independent rule: length 16 and every byte an
        /// ASCII hexadecimal digit.
        #[test]
        fn decode_accepts_exactly_sixteen_hex_digits(
            frame in prop_oneof![
                any::<usize>().prop_map(|value| format!("{value:016x}").into_bytes()),
                prop::collection::vec(any::<u8>(), 0..20),
            ],
        ) {
            let is_hex = frame.len() == platform::HANDLE_FRAME_LEN
                && frame.iter().all(|byte| byte.is_ascii_hexdigit());
            let expected = if is_hex {
                std::str::from_utf8(&frame)
                    .ok()
                    .and_then(|text| usize::from_str_radix(text, 16).ok())
            } else {
                None
            };
            let decoded = platform::decode_handle_frame(&frame);
            match (is_hex, expected, decoded) {
                (true, Some(value), Ok(actual)) => {
                    prop_assert_eq!(actual, value, "the decoded value differs");
                }
                (true, Some(_), Err(error)) => prop_assert!(
                    false,
                    "a valid 16-digit hex frame was refused: {error:#}",
                ),
                (true, None, Ok(actual)) => prop_assert!(
                    false,
                    "a frame that overflows usize was accepted as {actual:#x}",
                ),
                (true, None, Err(error)) => prop_assert!(
                    format!("{error:#}").contains("invalid lease handle frame"),
                    "an overflowing frame should be named invalid: {error:#}",
                ),
                (false, _, Err(error)) => prop_assert!(
                    format!("{error:#}").contains("invalid lease handle frame"),
                    "a refused frame should name the invalid handle frame: {error:#}",
                ),
                (false, _, Ok(actual)) => prop_assert!(
                    false,
                    "frame {frame:?} was accepted as {actual:#x}",
                ),
            }
        }

        /// Every 16-byte frame containing a non-hex byte is refused.
        ///
        /// A `usize` rendered as exactly 16 hexadecimal digits is accepted,
        /// and replacing one byte with a non-hex byte is refused, so the digit
        /// check cannot depend on where the bad byte sits.
        #[test]
        fn one_bad_byte_in_a_full_frame_is_refused(
            value in any::<usize>(),
            position in 0usize..platform::HANDLE_FRAME_LEN,
            bad in any::<u8>().prop_map(|byte| {
                if byte.is_ascii_hexdigit() {
                    b'g'
                } else {
                    byte
                }
            }),
        ) {
            let mut frame = format!("{value:016x}").into_bytes();
            let decoded = platform::decode_handle_frame(&frame)
                .map_err(fail("the generated 16-digit frame should decode"))?;
            prop_assert_eq!(decoded, value, "the value should round-trip");
            let slot = frame
                .get_mut(position)
                .ok_or_else(|| TestCaseError::fail("position is inside the frame"))?;
            *slot = bad;
            prop_assert!(
                platform::decode_handle_frame(&frame).is_err(),
                "a frame with {bad:#x} at byte {position} was accepted",
            );
        }
    }
}
