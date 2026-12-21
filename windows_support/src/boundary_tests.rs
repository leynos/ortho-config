//! Portable regressions for teardown and native input validation.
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
