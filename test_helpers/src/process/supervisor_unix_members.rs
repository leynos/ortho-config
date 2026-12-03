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
    let mut matched = BTreeSet::new();
    for (group, state) in group_members(&wanted, deadline)? {
        if let Some(number) = member_group_number(group, state, &wanted, kind) {
            matched.insert(number);
        }
    }
    Ok(matched.into_iter().collect())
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
