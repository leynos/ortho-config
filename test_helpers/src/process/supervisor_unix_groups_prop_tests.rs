//! Property tests for the descendant freeze.
//!
//! These properties over generated group sets and running members complement
//! the scripted deadline regressions in the parent module.

use super::super::{FreezeSteps, MonotonicClock, SystemClock, freeze_new_groups, stable_after};
use proptest::prelude::*;
use std::collections::BTreeSet;
use std::io;
use std::time::{Duration, Instant};

/// The stable steps type used only by [`freeze_new_groups`] tests.
type ScriptSteps<'a, C, Scan, Freeze> =
    FreezeSteps<'a, C, Scan, Freeze, fn(&BTreeSet<u32>, Instant) -> io::Result<bool>>;

/// Build a [`FreezeSteps`] whose scan is unused by [`freeze_new_groups`].
fn scripted<C, Scan, Freeze>(
    clock: &C,
    deadline: Instant,
    scan: Scan,
    freeze: Freeze,
) -> ScriptSteps<'_, C, Scan, Freeze>
where
    C: MonotonicClock,
    Scan: FnMut(Instant) -> io::Result<Vec<u32>>,
    Freeze: FnMut(u32) -> io::Result<()>,
{
    FreezeSteps {
        clock,
        deadline,
        scan,
        freeze,
        stable: |_, _| Ok(false),
    }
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
                    &mut scripted(&SystemClock, deadline, |_| Ok(Vec::new()), |group| {
                        calls.push(group);
                        Ok(())
                    }),
                    &mut frozen,
                    observed.iter().copied().collect(),
                )
                .expect("the injected freeze cannot fail");
            }

            let after_all = frozen.clone();
            let final_scan = observed_sets.last().cloned().unwrap_or_default();
            freeze_new_groups(
                &mut scripted(&SystemClock, deadline, |_| Ok(Vec::new()), |_| Ok(())),
                &mut frozen,
                final_scan.iter().copied().collect(),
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
                &mut scripted(
                    &SystemClock,
                    Instant::now() + Duration::from_secs(5),
                    |_| Ok(Vec::new()),
                    |group| {
                        assert!(calls.insert(group), "group {group} was frozen twice");
                        Ok(())
                    },
                ),
                &mut set,
                observed.iter().copied().collect(),
            )
            .expect("the injected freeze cannot fail");

            prop_assert!(frozen.is_subset(&set), "the frozen set never shrinks");
            prop_assert!(observed.is_subset(&set), "every observed group is recorded");
            let expected: BTreeSet<u32> = observed.difference(&frozen).copied().collect();
            prop_assert_eq!(calls, expected, "only new groups are frozen");
        }
}
