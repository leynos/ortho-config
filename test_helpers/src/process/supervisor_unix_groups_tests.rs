//! Fixed-point behaviour of the descendant freeze.
//!
//! The scan, freeze and stability steps are scripted so convergence and
//! the expired-budget path are deterministic and signal no real process.

use super::{freeze_groups_until_stable, freeze_new_groups, stable_after, wait_for_members};
use proptest::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io;
use std::time::{Duration, Instant};

/// A group first seen on a later pass is frozen and included.
#[test]
fn a_newly_observed_group_is_frozen_on_the_next_pass() {
    let scans = RefCell::new(vec![vec![10], vec![10, 20], vec![10, 20]]);
    let stable = RefCell::new(vec![false, false, true]);
    let frozen = RefCell::new(Vec::new());
    let result = freeze_groups_until_stable(
        Instant::now() + Duration::from_secs(5),
        |_| Ok(scans.borrow_mut().remove(0)),
        |group| {
            frozen.borrow_mut().push(group);
            Ok(())
        },
        |_, _| Ok(stable.borrow_mut().remove(0)),
    )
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
    let error = freeze_groups_until_stable(
        Instant::now(),
        |_| Ok(Vec::new()),
        |_| Ok(()),
        |_, _| Ok(false),
    )
    .expect_err("a set that never stabilises must time out");

    assert_eq!(
        error.kind(),
        io::ErrorKind::TimedOut,
        "the error is the teardown timeout: {error}",
    );
}

/// Sleep until a margin past `deadline`, so the next check must fail.
///
/// Waiting on the monotonic clock rather than a fixed duration keeps the test
/// independent of scheduling delay: however late this closure runs, it returns
/// only after the shared deadline has passed.
fn sleep_past(deadline: Instant) {
    let remaining = deadline.saturating_duration_since(Instant::now());
    std::thread::sleep(remaining + Duration::from_millis(5));
}

/// A scan that consumes the budget stops the loop before any freeze signal.
///
/// The scan closure advances the clock past the deadline it was given; the
/// post-scan deadline check must then report the timeout without calling the
/// freeze closure.
#[test]
fn a_scan_that_exhausts_the_budget_prevents_freezing() {
    let deadline = Instant::now() + Duration::from_millis(10);
    let frozen = RefCell::new(Vec::new());
    let error = freeze_groups_until_stable(
        deadline,
        |limit| {
            sleep_past(limit);
            Ok(vec![10])
        },
        |group| {
            frozen.borrow_mut().push(group);
            Ok(())
        },
        |_, _| Ok(true),
    )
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
    let deadline = Instant::now() + Duration::from_millis(10);
    let frozen = RefCell::new(Vec::new());
    let error = freeze_groups_until_stable(
        deadline,
        |_| Ok(vec![10, 20]),
        |group| {
            frozen.borrow_mut().push(group);
            if group == 10 {
                sleep_past(deadline);
            }
            Ok(())
        },
        |_, _| Ok(true),
    )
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

proptest! {
        /// The stability decision is exactly "nothing runs and nothing is new".
        #[test]
        fn stability_holds_exactly_when_nothing_runs_or_is_unseen(
            frozen in proptest::collection::btree_set(0u32..32, 0..8),
            running in proptest::collection::vec(0u32..32, 0..4),
            observed in proptest::collection::vec(0u32..32, 0..4),
        ) {
            let expected = running.is_empty()
                && observed.iter().all(|group| frozen.contains(group));
            prop_assert_eq!(
                stable_after(&frozen, &running, &observed),
                expected,
                "stability must match the running-and-new-group predicate",
            );
        }

        /// Repeated freezing reaches a fixed point, grows monotonically, and
        /// freezes each group at most once.
        #[test]
        fn repeated_freezing_reaches_a_fixed_point(
            observed_sets in proptest::collection::vec(
                proptest::collection::btree_set(0u32..64, 0..8),
                0..8,
            ),
        ) {
            let mut frozen = BTreeSet::new();
            let mut calls = Vec::new();
            let deadline = Instant::now() + Duration::from_secs(5);
            for observed in &observed_sets {
                freeze_new_groups(
                    &mut frozen,
                    observed.iter().copied().collect(),
                    deadline,
                    &mut |group| {
                        calls.push(group);
                        Ok(())
                    },
                )
                .expect("the injected freeze cannot fail");
            }

            let after_all = frozen.clone();
            let final_scan = observed_sets.last().cloned().unwrap_or_default();
            freeze_new_groups(
                &mut frozen,
                final_scan.iter().copied().collect(),
                deadline,
                &mut |_| Ok(()),
            )
            .expect("the injected freeze cannot fail");
            prop_assert_eq!(&frozen, &after_all, "a repeated final scan adds nothing");

            for observed in &observed_sets {
                prop_assert!(
                    observed.is_subset(&frozen),
                    "every observed group reaches the frozen set",
                );
            }
            let mut unique = calls.clone();
            unique.sort_unstable();
            unique.dedup();
            prop_assert_eq!(unique.len(), calls.len(), "no group is frozen twice");
        }

        /// Freezing only adds groups and freezes each new group once.
        #[test]
        fn freezing_only_grows_and_freezes_once(
            frozen in proptest::collection::btree_set(0u32..64, 0..20),
            observed in proptest::collection::btree_set(0u32..64, 0..20),
        ) {
            let mut set = frozen.clone();
            let mut calls = BTreeSet::new();
            freeze_new_groups(
                &mut set,
                observed.iter().copied().collect(),
                Instant::now() + Duration::from_secs(5),
                &mut |group| {
                    assert!(calls.insert(group), "group {group} was frozen twice");
                    Ok(())
                },
            )
            .expect("the injected freeze cannot fail");

            prop_assert!(frozen.is_subset(&set), "the frozen set never shrinks");
            prop_assert!(observed.is_subset(&set), "every observed group is recorded");
            let expected: BTreeSet<u32> = observed.difference(&frozen).copied().collect();
            prop_assert_eq!(calls, expected, "only new groups are frozen");
        }
}

/// A running member of the supervisor's group is stopped again before the set
/// can be reported stable.
///
/// This is the state left by a member forked during the first `SIGSTOP`: it
/// still runs in the supervisor's group and can call `setpgid` after the
/// nested scan unless the stability check re-freezes it.
#[cfg(unix)]
#[test]
fn a_running_supervisor_group_member_is_refrozen_before_stability() {
    use super::super::scan::{self, GroupId, ProcessId};
    use super::{TreeScan, TreeScope, freeze_descendant_groups};
    use nix::sys::signal::{Signal, killpg};
    use nix::unistd::{Pid, getpgrp};
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};

    /// Kill the test's dedicated group even when an assertion fails.
    struct GroupGuard {
        /// The dedicated process group to kill.
        group: Pid,
        /// The spawned group leader, reaped after the kill.
        child: Option<Child>,
    }

    impl Drop for GroupGuard {
        fn drop(&mut self) {
            let _kill = killpg(self.group, Signal::SIGKILL);
            if let Some(mut child) = self.child.take() {
                let _wait = child.wait();
            }
        }
    }

    let child = Command::new("sleep")
        .arg("60")
        .process_group(0)
        .spawn()
        .expect("the supervised group should start");
    let root = child.id();
    let group = Pid::from_raw(i32::try_from(root).expect("the child PID fits a Unix pid"));
    let _guard = GroupGuard {
        group,
        child: Some(child),
    };
    let caller_group = GroupId::new(getpgrp().as_raw());
    let tree = TreeScan::new(
        ProcessId::new(root),
        TreeScope::Descendants {
            supervisor_group: group,
            caller_group,
        },
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    let frozen = freeze_descendant_groups(&tree, deadline)
        .expect("a running supervisor-group member should be re-frozen and converge");
    assert!(
        frozen.is_empty(),
        "no nested group was observed: {frozen:?}",
    );
    let state = scan::process_state(
        ProcessId::new(root),
        Instant::now() + Duration::from_secs(5),
    )
    .expect("the supervised member should be observable")
    .expect("the supervised member should still exist");
    assert!(
        state.is_stopped(),
        "the supervisor-group member must be stopped before stability: {state:?}",
    );
}
