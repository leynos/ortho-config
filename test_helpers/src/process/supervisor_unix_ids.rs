//! Process identifiers and states used by Unix supervisor-tree scans.

/// A process identifier used by the scans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ProcessId(u32);

impl ProcessId {
    /// Wrap a raw process identifier.
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// The raw identifier the process table reports.
    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// A process-group identifier signalled by teardown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GroupId(i32);

impl GroupId {
    /// Wrap a raw process-group identifier.
    pub const fn new(raw: i32) -> Self {
        Self(raw)
    }

    /// The raw identifier the process table reports.
    pub const fn raw(self) -> i32 {
        self.0
    }

    /// A positive group number fit for a report.
    pub fn number(self) -> Option<u32> {
        u32::try_from(self.0).ok()
    }
}

/// One process-table state character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessState(char);

impl ProcessState {
    /// Wrap a state character from the process table.
    pub const fn new(state: char) -> Self {
        Self(state)
    }

    /// Whether the process can still run and write.
    ///
    /// On Linux a thread-group leader can be a zombie while other threads in
    /// its group still run. Every row read from `/proc` is therefore folded
    /// with its thread group by [`linux_process_fields`] before this predicate
    /// sees it, so a zombie leader is reported as live whenever any thread in
    /// the group remains live.
    pub const fn is_live(self) -> bool {
        !matches!(self.0, 'Z' | 'X')
    }

    /// Whether the process is stopped.
    pub const fn is_stopped(self) -> bool {
        matches!(self.0, 'T' | 't')
    }

    /// Whether the process has exited but has not been reaped.
    pub const fn is_dead(self) -> bool {
        matches!(self.0, 'Z' | 'X')
    }

    /// Whether the process could still start another descendant.
    pub const fn is_running(self) -> bool {
        !self.is_stopped() && !self.is_dead()
    }
}

/// The group number when `group` is a signallable nested group.
///
/// Groups 0 and 1 are never signalled, members of the supervisor's own group
/// die with it rather than with a nested-group kill, and the caller's own
/// group is never signalled.
pub fn nested_group_number(
    group: GroupId,
    supervisor_group: GroupId,
    caller_group: GroupId,
) -> Option<u32> {
    if group.raw() <= 1 {
        return None;
    }
    if group == supervisor_group || group == caller_group {
        return None;
    }
    group.number()
}
