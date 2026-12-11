//! Group-member queries for Unix supervisor teardown.
//!
//! Both platform snapshots carry each process's state, so one filter answers
//! whether a recorded group still has a live member or a member that could
//! still start a descendant. Keeping this separate from the scan parser lets
//! the freeze loop ask both questions without rescanning the table itself.

use super::{GroupId, ProcessEntry, ProcessState, process_snapshot};
use std::collections::{BTreeSet, HashSet};
use std::io;
use std::time::Instant;

/// Which members of a recorded group matter to a teardown step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MemberKind {
    /// A non-zombie member: teardown has not finished with the group.
    Live,
    /// A member that could still start another descendant.
    Running,
}

impl MemberKind {
    /// Whether `state` is a member of this kind.
    const fn accepts(self, state: ProcessState) -> bool {
        match self {
            Self::Live => state.is_live(),
            Self::Running => state.is_running(),
        }
    }
}

/// The recorded groups that still have a live (non-zombie) member.
pub(super) fn groups_with_live_members(groups: &[u32], deadline: Instant) -> io::Result<Vec<u32>> {
    groups_with_members(groups, deadline, MemberKind::Live)
}

/// The recorded groups that still have a member that could start a child.
pub(super) fn groups_with_running_members(
    groups: &[u32],
    deadline: Instant,
) -> io::Result<Vec<u32>> {
    groups_with_members(groups, deadline, MemberKind::Running)
}

/// The recorded groups that still have a member matching `kind`.
fn groups_with_members(
    groups: &[u32],
    deadline: Instant,
    kind: MemberKind,
) -> io::Result<Vec<u32>> {
    if groups.is_empty() {
        return Ok(Vec::new());
    }
    let wanted = wanted_groups(groups);
    Ok(matched_groups(
        group_members(&wanted, deadline)?,
        &wanted,
        kind,
    ))
}

/// The sorted, deduplicated numbers of wanted groups with a member of `kind`.
fn matched_groups(
    entries: impl IntoIterator<Item = (GroupId, ProcessState)>,
    wanted: &HashSet<GroupId>,
    kind: MemberKind,
) -> Vec<u32> {
    let mut matched = BTreeSet::new();
    for (group, state) in entries {
        if let Some(number) = member_group_number(group, state, wanted, kind) {
            matched.insert(number);
        }
    }
    matched.into_iter().collect()
}

/// Members of the wanted groups, read from a process snapshot.
fn group_members(
    wanted: &HashSet<GroupId>,
    deadline: Instant,
) -> io::Result<Vec<(GroupId, ProcessState)>> {
    let entries = process_snapshot(deadline)?;
    Ok(entries
        .into_iter()
        .filter_map(|entry| wanted_member(entry, wanted))
        .collect())
}

/// The group and state when `entry` belongs to a wanted group.
fn wanted_member(
    entry: ProcessEntry,
    wanted: &HashSet<GroupId>,
) -> Option<(GroupId, ProcessState)> {
    let group = GroupId::new(entry.group);
    wanted.contains(&group).then_some((group, entry.state))
}

/// The recorded group numbers as the numeric form the process table reports.
fn wanted_groups(groups: &[u32]) -> HashSet<GroupId> {
    groups
        .iter()
        .filter_map(|group| i32::try_from(*group).ok().map(GroupId::new))
        .collect()
}

/// The group number when the row names a member matching `kind`.
fn member_group_number(
    group: GroupId,
    state: ProcessState,
    wanted: &HashSet<GroupId>,
    kind: MemberKind,
) -> Option<u32> {
    if !wanted.contains(&group) || !kind.accepts(state) {
        return None;
    }
    group.number()
}

#[cfg(test)]
mod tests {
    //! Member queries over generated and unordered group rows.

    use super::{GroupId, MemberKind, ProcessState, matched_groups, wanted_groups};
    use proptest::prelude::*;
    use std::collections::HashSet;

    /// The result is sorted, deduplicated, and filtered by member state.
    #[test]
    fn matched_groups_are_sorted_and_deduplicated() {
        let wanted = wanted_groups(&[30, 10]);
        let matched = matched_groups(
            vec![
                (GroupId::new(30), ProcessState::new('R')),
                (GroupId::new(10), ProcessState::new('Z')),
                (GroupId::new(30), ProcessState::new('S')),
                (GroupId::new(10), ProcessState::new('T')),
                (GroupId::new(20), ProcessState::new('R')),
            ],
            &wanted,
            MemberKind::Live,
        );

        assert_eq!(
            matched,
            vec![10, 30],
            "only wanted groups with live members are reported, sorted and deduplicated",
        );
    }

    /// A running query ignores stopped and dead members.
    #[test]
    fn running_members_exclude_stopped_and_dead_rows() {
        let wanted: HashSet<GroupId> = wanted_groups(&[7]);
        let matched = matched_groups(
            vec![
                (GroupId::new(7), ProcessState::new('T')),
                (GroupId::new(7), ProcessState::new('Z')),
            ],
            &wanted,
            MemberKind::Running,
        );

        assert!(
            matched.is_empty(),
            "a stopped or dead member cannot start another descendant: {matched:?}",
        );
    }

    proptest! {
        /// The result is a sorted subset of the wanted groups, and a group is
        /// present exactly when one of its rows matches the requested kind.
        #[test]
        fn matched_groups_are_a_sorted_subset(
            wanted_groups_raw in proptest::collection::vec(2u32..64, 0..12),
            rows in proptest::collection::vec((2u32..64, 0u8..4), 0..24),
        ) {
            let wanted = wanted_groups(&wanted_groups_raw);
            let entries: Vec<(GroupId, ProcessState)> = rows
                .iter()
                .map(|(group, state_index)| {
                    let state = match *state_index {
                        0 => 'R',
                        1 => 'S',
                        2 => 'T',
                        _ => 'Z',
                    };
                    (
                        GroupId::new(i32::try_from(*group).expect("the group fits i32")),
                        ProcessState::new(state),
                    )
                })
                .collect();
            let matched = matched_groups(entries.clone(), &wanted, MemberKind::Live);

            prop_assert!(matched.iter().all(|number| wanted_groups_raw.contains(number)));
            prop_assert!(matched.is_sorted(), "the report is sorted");
            for group in 2u32..64 {
                let wanted_group = GroupId::new(i32::try_from(group).expect("the group fits i32"));
                let has_live = entries
                    .iter()
                    .any(|(candidate, state)| *candidate == wanted_group && state.is_live());
                let reported = matched.contains(&group);
                prop_assert_eq!(
                    reported,
                    has_live && wanted.contains(&wanted_group),
                    "group {} is reported exactly when a live wanted row names it",
                    group,
                );
            }
        }
    }
}
