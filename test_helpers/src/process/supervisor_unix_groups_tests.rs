//! Fixed-point behaviour of the descendant freeze.
//!
//! The scan, freeze, stability and clock steps are scripted so convergence and
//! the expired-budget path are deterministic and signal no real process. The
//! scripted clock makes budget exhaustion independent of scheduling delay.

use super::signals::wait_for_members;
use super::{FreezeSteps, MonotonicClock, freeze_groups_until_stable, stable_after};
use std::cell::Cell;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// A monotonic clock a test can advance by a scripted amount.
struct ScriptedClock {
    /// The clock's current reading.
    now: Rc<Cell<Instant>>,
}

impl ScriptedClock {
    /// Create a clock starting at `start`.
    fn starting_at(start: Instant) -> Self {
        Self {
            now: Rc::new(Cell::new(start)),
        }
    }

    /// A handle that advances this clock.
    fn handle(&self) -> Hand {
        Hand {
            now: Rc::clone(&self.now),
        }
    }
}

impl super::MonotonicClock for ScriptedClock {
    fn now(&self) -> Instant {
        self.now.get()
    }
}

/// The controllable handle for a [`ScriptedClock`].
struct Hand {
    /// The clock's current reading.
    now: Rc<Cell<Instant>>,
}

impl Hand {
    /// Advance the clock past `deadline` by `margin`.
    fn exhaust(&self, deadline: Instant, margin: Duration) {
        self.now.set(deadline + margin);
    }
}

/// The scripted clock's current readings returned by each callback.
fn clock() -> ScriptedClock {
    ScriptedClock::starting_at(Instant::now())
}

/// The inputs to one scripted freeze run.
struct Script<'a, C, Scan, Freeze, Stable> {
    /// The clock used to judge the deadline.
    clock: &'a C,
    /// The deadline for the whole run.
    deadline: Instant,
    /// One scan of the observed groups.
    scan: Scan,
    /// The signal that freezes one group.
    freeze: Freeze,
    /// Whether the recorded set is stable.
    stable: Stable,
}

/// Run the driver with the three scripted callbacks supplied by a test.
fn run_scripted<C, Scan, Freeze, Stable>(
    script: Script<'_, C, Scan, Freeze, Stable>,
) -> io::Result<BTreeSet<u32>>
where
    C: MonotonicClock,
    Scan: FnMut(Instant) -> io::Result<Vec<u32>>,
    Freeze: FnMut(u32) -> io::Result<()>,
    Stable: FnMut(&BTreeSet<u32>, Instant) -> io::Result<bool>,
{
    let mut steps = FreezeSteps {
        clock: script.clock,
        deadline: script.deadline,
        scan: script.scan,
        freeze: script.freeze,
        stable: script.stable,
    };
    freeze_groups_until_stable(&mut steps)
}

/// A group first seen on a later pass is frozen and included.
#[test]
fn a_newly_observed_group_is_frozen_on_the_next_pass() {
    let clock = clock();
    let scans = RefCell::new(vec![vec![10], vec![10, 20], vec![10, 20]]);
    let stable = RefCell::new(vec![false, false, true]);
    let frozen = RefCell::new(Vec::new());
    let result = run_scripted(Script {
        clock: &clock,
        deadline: clock.now() + Duration::from_secs(5),
        scan: |_| Ok(scans.borrow_mut().remove(0)),
        freeze: |group| {
            frozen.borrow_mut().push(group);
            Ok(())
        },
        stable: |_: &BTreeSet<u32>, _| Ok(stable.borrow_mut().remove(0)),
    })
    .expect("the scripted scan should converge");

    assert_eq!(
        result,
        BTreeSet::from([10, 20]),
        "the fixed point contains every observed group",
    );
    assert_eq!(
        *frozen.borrow(),
        vec![10, 20],
        "each group is frozen once, in discovery order",
    );
}

/// A set that never stabilises reports the teardown timeout.
#[test]
fn an_expired_budget_is_reported() {
    let clock = clock();
    let start = clock.now();
    let error = run_scripted(Script {
        clock: &clock,
        deadline: start,
        scan: |_| Ok(Vec::new()),
        freeze: |_| Ok(()),
        stable: |_: &BTreeSet<u32>, _| Ok(false),
    })
    .expect_err("a set that never stabilises must time out");

    assert_eq!(
        error.kind(),
        io::ErrorKind::TimedOut,
        "the error is the teardown timeout: {error}",
    );
}

/// A scan that consumes the budget stops the loop before any freeze signal.
///
/// The scan closure advances the scripted clock past the deadline it was
/// given; the post-scan deadline check must then report the timeout without
/// calling the freeze closure.
#[test]
fn a_scan_that_exhausts_the_budget_prevents_freezing() {
    let clock = clock();
    let deadline = clock.now() + Duration::from_millis(10);
    let hand = clock.handle();
    let frozen = RefCell::new(Vec::new());
    let error = run_scripted(Script {
        clock: &clock,
        deadline,
        scan: |limit| {
            hand.exhaust(limit, Duration::from_millis(5));
            Ok(vec![10])
        },
        freeze: |group| {
            frozen.borrow_mut().push(group);
            Ok(())
        },
        stable: |_: &BTreeSet<u32>, _| Ok(true),
    })
    .expect_err("a scan past the deadline must time out");

    assert_eq!(
        error.kind(),
        io::ErrorKind::TimedOut,
        "the error is the teardown timeout: {error}",
    );
    assert!(
        frozen.borrow().is_empty(),
        "no group is frozen after the scan exhausted the budget: {:?}",
        frozen.borrow(),
    );
}

/// A freeze signal that consumes the budget stops later signals.
///
/// Freezing the first observed group advances the clock past the deadline; the
/// deadline check before the second signal must fail, report the group already
/// identified, and leave the second group un-frozen.
#[test]
fn a_freeze_that_exhausts_the_budget_prevents_later_signals() {
    let clock = clock();
    let deadline = clock.now() + Duration::from_millis(10);
    let hand = clock.handle();
    let frozen = RefCell::new(Vec::new());
    let error = run_scripted(Script {
        clock: &clock,
        deadline,
        scan: |_| Ok(vec![10, 20]),
        freeze: |group| {
            frozen.borrow_mut().push(group);
            if group == 10 {
                hand.exhaust(deadline, Duration::from_millis(5));
            }
            Ok(())
        },
        stable: |_: &BTreeSet<u32>, _| Ok(true),
    })
    .expect_err("a freeze past the deadline must time out");

    assert_eq!(
        error.kind(),
        io::ErrorKind::TimedOut,
        "the error is the teardown timeout: {error}",
    );
    assert_eq!(
        *frozen.borrow(),
        vec![10],
        "the second group is not frozen after the budget expired",
    );
    assert!(
        error.to_string().contains("identified groups: {10}"),
        "the timeout names the group frozen before expiry: {error}",
    );
}

/// Exhausting the budget during the last freeze skips the stability check.
#[test]
fn a_last_freeze_that_exhausts_the_budget_does_not_start_the_stability_check() {
    let clock = clock();
    let deadline = clock.now() + Duration::from_millis(10);
    let hand = clock.handle();
    let stability_ran = Cell::new(false);
    let error = run_scripted(Script {
        clock: &clock,
        deadline,
        scan: |_| Ok(vec![10]),
        freeze: |_| {
            hand.exhaust(deadline, Duration::from_millis(5));
            Ok(())
        },
        stable: |_: &BTreeSet<u32>, _| {
            stability_ran.set(true);
            Ok(true)
        },
    })
    .expect_err("a final freeze past the deadline must time out");

    assert!(
        !stability_ran.get(),
        "the stability check must not start after the budget expired",
    );
    assert_eq!(
        error.kind(),
        io::ErrorKind::TimedOut,
        "the error is the teardown timeout: {error}",
    );
}

/// A stability scan that crosses the deadline cannot return success.
#[test]
fn a_stable_result_after_the_budget_expired_is_rejected() {
    let clock = clock();
    let deadline = clock.now() + Duration::from_millis(10);
    let hand = clock.handle();
    let error = run_scripted(Script {
        clock: &clock,
        deadline,
        scan: |_| Ok(vec![10]),
        freeze: |_| Ok(()),
        stable: |_: &BTreeSet<u32>, _| {
            hand.exhaust(deadline, Duration::from_millis(5));
            Ok(true)
        },
    })
    .expect_err("a stable result observed after expiry must time out");

    assert_eq!(
        error.kind(),
        io::ErrorKind::TimedOut,
        "the error is the teardown timeout: {error}",
    );
}

/// A stopped set with no new group is stable.
#[test]
fn a_stopped_set_with_no_new_group_is_stable() {
    let frozen = BTreeSet::from([10, 20]);
    assert!(
        stable_after(&frozen, &[], &[10, 20]),
        "a stopped set with no new group should be stable",
    );
}

/// A live member or a group outside the set keeps the freeze unstable.
#[test]
fn running_members_and_new_groups_are_unstable() {
    let frozen = BTreeSet::from([10]);
    assert!(
        !stable_after(&frozen, &[10], &[]),
        "a group with a running member should not be stable",
    );
    assert!(
        !stable_after(&frozen, &[], &[10, 20]),
        "an observed group outside the frozen set should not be stable",
    );
}

/// A survivor query that empties on the next pass finishes the wait.
#[test]
fn a_wait_finishes_once_no_group_survives() {
    let scans = RefCell::new(vec![vec![7], Vec::new()]);
    let survivors = wait_for_members(Instant::now() + Duration::from_secs(5), |_| {
        Ok(scans.borrow_mut().remove(0))
    })
    .expect("the scripted survivor query should finish");

    assert!(
        survivors.is_empty(),
        "the wait returns the final empty survivor list: {survivors:?}",
    );
}

/// An expired budget reports the groups still live at the first check.
#[test]
fn an_expired_wait_reports_the_current_survivors() {
    let survivors = wait_for_members(Instant::now(), |_| Ok(vec![7, 3]))
        .expect("an expired wait returns its survivors rather than failing");

    assert_eq!(
        survivors,
        vec![7, 3],
        "the expired wait reports the groups it observed",
    );
}

#[path = "supervisor_unix_groups_prop_tests.rs"]
mod prop_tests;
