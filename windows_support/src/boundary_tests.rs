//! Portable regressions for teardown and native input validation.
#[cfg(not(miri))]
use proptest::strategy::Strategy as _;

/// A zero count during root shutdown cannot release a waiting contender.
#[test]
fn confirmation_requires_both_root_exit_and_empty_job() {
    for (root_exited, active, expected) in [
        (false, 0, false),
        (true, 1, false),
        (false, 1, false),
        (true, 0, true),
    ] {
        let report = crate::TreeTermination::confirmed(root_exited, active);
        assert_eq!(
            report.is_some(),
            expected,
            "incorrect confirmation for root_exited={root_exited}, active={active}"
        );
    }
}

use super::{members, transfer};
use std::cell::Cell;
use std::io;

#[test]
fn process_counts_must_match_and_fit() {
    for assigned in 0..=4 {
        for listed in 0..=4 {
            for capacity in 0..=3 {
                check_snapshot(assigned, listed, capacity);
            }
        }
    }
    assert!(members(2, 2, &[42, 0]).is_err(), "accepted null process");
    #[cfg(target_pointer_width = "64")]
    assert!(
        members(1, 1, &[usize::MAX]).is_err(),
        "truncated process ID"
    );
}

/// Observe exactly when the adapter relinquishes a local duplicate.
struct Token<'a>(&'a Cell<u32>);

impl Drop for Token<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn duplicate_has_one_owner_on_every_path() {
    for disk in [false, true] {
        let drops = Cell::new(0);
        let result = transfer(
            b"000000000000002a",
            |id| {
                assert_eq!(id, 42, "lookup must use the child-local value");
                Ok(Token(&drops))
            },
            |_| disk,
        );
        assert_eq!(result.is_ok(), disk, "only disk handles transfer");
        assert_eq!(
            drops.get(),
            u32::from(!disk),
            "only rejected handles drop immediately"
        );
        drop(result);
        assert_eq!(drops.get(), 1, "duplicate must drop once");
    }
    let failure = transfer::<()>(
        b"000000000000002a",
        |_| Err(io::ErrorKind::PermissionDenied.into()),
        |()| panic!("failed lookup has no handle"),
    );
    assert_eq!(
        failure.expect_err("lookup must fail").kind(),
        io::ErrorKind::PermissionDenied,
        "preserve duplication errors"
    );
}

#[test]
fn invalid_frames_never_reach_the_kernel() {
    for frame in [
        b"".as_slice(),
        b"000000000000001",
        b"00000000000000000",
        b"0000000000000000",
        b"ffffffffffffffff",
        b"00000000ffffffff",
        b"+000000000000001",
        b"000000000000000g",
        b"000000000000000\xff",
    ] {
        let result = transfer::<()>(frame, |_| panic!("looked up {frame:?}"), |()| true);
        assert!(result.is_err(), "accepted invalid frame {frame:?}");
    }
}

#[cfg(not(miri))]
proptest::proptest! {
    #[test]
    fn child_handle_round_trip(value in proptest::prop_oneof![1..=0x7fff_ffff_u64, proptest::prelude::any::<u64>()]) {
        let text = format!("{value:016x}");
        let result = transfer(text.as_bytes(), Ok, |_| true);
        let expected = (1..=0x7fff_ffff).contains(&value).then_some(value);
        proptest::prop_assert_eq!(result.ok().and_then(|id| u64::try_from(id).ok()), expected);
    }

    /// A frame is accepted exactly when it is 16 hex digits naming a
    /// positive signed 32-bit handle value.
    ///
    /// The generator mixes valid 16-digit frames with arbitrary byte slices
    /// of several lengths, so both the accepted and the refused branches are
    /// exercised and compared against an independent rule.
    #[test]
    fn transfer_accepts_exactly_sixteen_hex_digits(
        frame in proptest::prop_oneof![
            proptest::prelude::any::<usize>()
                .prop_map(|value| format!("{value:016x}").into_bytes()),
            proptest::collection::vec(proptest::prelude::any::<u8>(), 0..20),
        ],
    ) {
        let expected = std::str::from_utf8(&frame)
            .ok()
            .filter(|text| {
                text.len() == 16 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
            .and_then(|text| i32::from_str_radix(text, 16).ok())
            .and_then(|raw| usize::try_from(raw).ok())
            .filter(|&raw| raw != 0);
        let result = transfer(&frame, Ok, |_| true);
        match (expected, result) {
            (Some(value), Ok(actual)) => {
                proptest::prop_assert_eq!(actual, value, "the decoded value differs");
            }
            (Some(value), Err(error)) => proptest::prop_assert!(
                false,
                "valid frame {value:#x} was refused: {error}",
            ),
            (None, Ok(actual)) => proptest::prop_assert!(
                false,
                "frame {frame:?} was accepted as {actual:#x}",
            ),
            (None, Err(error)) => proptest::prop_assert!(
                error.to_string().contains("invalid lease handle frame"),
                "a refused frame should name the invalid handle frame: {error}",
            ),
        }
    }

    /// Replacing one byte of a valid frame with a non-hex byte is refused,
    /// so the digit check cannot depend on where the bad byte sits.
    #[test]
    fn one_bad_byte_in_a_full_frame_is_refused(
        value in 1..=0x7fff_ffff_usize,
        position in 0usize..16,
        bad in proptest::prelude::any::<u8>().prop_map(|byte| {
            if byte.is_ascii_hexdigit() { b'g' } else { byte }
        }),
    ) {
        let mut frame = format!("{value:016x}").into_bytes();
        proptest::prop_assert_eq!(
            transfer(&frame, Ok, |_| true).ok(),
            Some(value),
            "the generated 16-digit frame should decode",
        );
        let slot = frame
            .get_mut(position)
            .expect("position is inside the 16-byte frame");
        *slot = bad;
        proptest::prop_assert!(
            transfer::<usize>(&frame, |_| panic!("looked up invalid frame"), |_| true).is_err(),
            "a frame with {bad:#x} at byte {position} was accepted",
        );
    }
}

/// Compare a snapshot with the independently enumerated valid counts.
fn check_snapshot(assigned: u32, listed: u32, capacity: usize) {
    let slots = vec![42; capacity];
    let result = members(assigned, listed, &slots);
    if assigned == listed && listed as usize <= capacity {
        assert_eq!(
            result.expect("valid list"),
            vec![42; listed as usize],
            "exact membership"
        );
    } else {
        assert!(
            result.is_err(),
            "accepted {assigned}/{listed} with {capacity} slots"
        );
    }
}
