//! Property checks for cleanup reservations and deadline caps.
//!
//! The runner derives its work window and cleanup cutoff from arithmetic over
//! caller-supplied budgets. These properties hold over the full millisecond
//! range rather than the handful of rows a table can carry: a reservation can
//! never outgrow its cleanup allowance or half the operation budget, and a
//! cleanup cutoff can never pass the operation deadline that owns it.

use super::super::Policy;
use super::super::implementation::cleanup;
use proptest::prelude::*;
use std::time::{Duration, Instant};

/// Largest millisecond budget the properties sample.
const MAX_BUDGET_MS: u64 = 60_000;

/// Fixed reader-cancellation lead that short cleanup windows must shrink.
const READER_STOP_LEAD: Duration = Duration::from_millis(50);

proptest! {
    #[test]
    fn cleanup_reservation_fits_inside_the_budget(
        timeout_ms in 0u64..=MAX_BUDGET_MS,
        cleanup_ms in 0u64..=MAX_BUDGET_MS,
    ) {
        let timeout = Duration::from_millis(timeout_ms);
        let cleanup = Duration::from_millis(cleanup_ms);
        let policy = Policy::new("property", timeout, cleanup, 1024);
        let reserved = policy.cleanup_reservation();
        let work = policy.work_timeout();

        prop_assert_eq!(reserved, cleanup.min(timeout / 2));
        prop_assert_eq!(
            Some(work),
            timeout.checked_sub(reserved),
            "work window is not the budget left after reserving cleanup"
        );
        prop_assert!(reserved <= cleanup);
        prop_assert!(work <= timeout);
        prop_assert!(work >= timeout / 2);
        prop_assert_eq!(work + reserved, timeout);
    }

    #[test]
    fn cleanup_deadlines_stay_within_the_operation_deadline(
        now_offset_ms in 0u64..=MAX_BUDGET_MS,
        allowance_ms in 0u64..=MAX_BUDGET_MS,
        deadline_offset_ms in 0u64..=MAX_BUDGET_MS,
    ) {
        let base = Instant::now();
        let now = base
            .checked_add(Duration::from_millis(now_offset_ms))
            .expect("sampled offset stays representable");
        let operation_deadline = base
            .checked_add(Duration::from_millis(deadline_offset_ms))
            .expect("sampled deadline stays representable");
        let allowance = Duration::from_millis(allowance_ms);

        let cleanup_deadline = cleanup::bounded_cleanup_deadline(now, allowance, operation_deadline);
        prop_assert_eq!(
            cleanup_deadline,
            (now + allowance).min(operation_deadline),
            "cleanup cutoff was not capped at the operation deadline"
        );
        prop_assert!(cleanup_deadline <= operation_deadline);

        let stop = cleanup::reader_stop_deadline(cleanup_deadline, now);
        let remaining = cleanup_deadline.saturating_duration_since(now);
        prop_assert!(stop <= cleanup_deadline);
        prop_assert_eq!(
            cleanup_deadline.saturating_duration_since(stop),
            READER_STOP_LEAD.min(remaining / 2),
            "reader stop did not shrink with a short cleanup window"
        );
    }
}
