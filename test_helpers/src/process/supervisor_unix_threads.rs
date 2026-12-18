//! Linux thread-group states for supervisor-tree scans.
//!
//! `/proc/<pid>/stat` describes the thread-group leader. A leader that is not
//! running—because it exited and remains a zombie, or because it is itself
//! stopped—can hide a running sibling thread, so the scan folds the leader's
//! state with its `/proc/<pid>/task` entries before reporting it. A group is
//! running if any thread is running, stopped if the only live threads are
//! stopped, and dead only when the whole group has exited. Every read is
//! bounded by the teardown deadline.

use cap_std::fs_utf8::Dir;
use std::io;
use std::time::Instant;

use super::super::super::{proc_stat_fields, process_entry_disappeared, read_proc_stat};
use super::{ProcessState, ensure_time_remaining};

/// The state reported when a zombie leader's task directory vanished.
///
/// A leader that also vanished is absent; a leader that still exists while its
/// thread group cannot be read is an error, because teardown must not treat an
/// uninspectable group as empty.
fn vanished_group_state(proc_directory: &Dir, process_id: u32) -> io::Result<Option<ProcessState>> {
    let relative_stat = format!("{process_id}/stat");
    match proc_directory.read_to_string(relative_stat.as_str()) {
        Ok(_) => Err(io::Error::other(
            "the thread group disappeared while its leader was a zombie",
        )),
        Err(stat_error) if process_entry_disappeared(&stat_error) => Ok(None),
        Err(stat_error) => Err(stat_error),
    }
}

/// One Linux process row with its thread group folded in.
///
/// The returned state is running if any thread is running, stopped if the only
/// live threads are stopped, and the leader's dead state when the whole group
/// has exited.
pub(super) fn linux_process_fields(
    proc_directory: &Dir,
    process_id: u32,
    deadline: Instant,
) -> io::Result<Option<(ProcessState, u32, i32, i32)>> {
    ensure_time_remaining(deadline, "reading the process table")?;
    let relative_stat = format!("{process_id}/stat");
    let Some(stat) = read_proc_stat(|| proc_directory.read_to_string(relative_stat.as_str()))?
    else {
        return Ok(None);
    };
    let (leader_char, parent, group, session) = proc_stat_fields(&stat)?;
    let leader_state = ProcessState::new(leader_char);
    let state = if leader_state.is_running() {
        leader_state
    } else {
        match live_thread_state(proc_directory, process_id, deadline, leader_state)? {
            Some(state) => state,
            None => return Ok(None),
        }
    };
    Ok(Some((state, parent, group, session)))
}

/// The state a non-running leader's thread group still carries.
///
/// Returns `None` when the leader itself vanished during the scan; such a
/// process is absent rather than confirmed dead. A leader that still exists
/// while its thread group cannot be read is an error: teardown must not treat
/// an uninspectable group as empty.
fn live_thread_state(
    proc_directory: &Dir,
    process_id: u32,
    deadline: Instant,
    leader_state: ProcessState,
) -> io::Result<Option<ProcessState>> {
    let relative_tasks = format!("{process_id}/task");
    let tasks = match proc_directory.read_dir(relative_tasks.as_str()) {
        Ok(tasks) => tasks,
        Err(error) if process_entry_disappeared(&error) => {
            return vanished_group_state(proc_directory, process_id);
        }
        Err(error) => return Err(error),
    };
    let mut stopped = None;
    for task_result in tasks {
        ensure_time_remaining(deadline, "reading a thread group")?;
        let task = task_result?;
        let Ok(thread_id) = task.file_name()?.parse::<u32>() else {
            continue;
        };
        let relative_stat = format!("{process_id}/task/{thread_id}/stat");
        let Some(stat) = read_proc_stat(|| proc_directory.read_to_string(relative_stat.as_str()))?
        else {
            continue;
        };
        let (state_char, ..) = proc_stat_fields(&stat)?;
        let state = ProcessState::new(state_char);
        if state.is_running() {
            return Ok(Some(state));
        }
        if state.is_live() {
            stopped = Some(state);
        }
    }
    Ok(Some(stopped.unwrap_or(leader_state)))
}

#[cfg(test)]
mod tests {
    //! The thread-group fold over a temporary `/proc`-shaped tree.
    //!
    //! Each case writes a leader row and zero or more thread rows into a
    //! capability-scoped directory and asks the fold for the group state. No
    //! real process is involved, so the running, stopped, dead, and vanished
    //! distinctions are deterministic.

    use super::{ProcessState, linux_process_fields, live_thread_state};
    use camino::Utf8PathBuf;
    use cap_std::ambient_authority;
    use cap_std::fs_utf8::Dir;
    use std::io;
    use std::time::{Duration, Instant};

    /// A temporary `/proc`-shaped tree and its open directory handle.
    struct FakeProc {
        /// The directory the fold reads through.
        directory: Dir,
        /// The temporary path that owns the tree.
        path: Utf8PathBuf,
    }

    impl FakeProc {
        /// Create an empty fake process table named for `case`.
        fn new(case: &str) -> io::Result<Self> {
            let path = Utf8PathBuf::try_from(std::env::temp_dir().join(format!(
                "ortho-config-thread-state-{}-{case}",
                std::process::id(),
            )))
            .expect("the temporary path should be UTF-8");
            Dir::create_ambient_dir_all(&path, ambient_authority())?;
            let directory = Dir::open_ambient_dir(&path, ambient_authority())?;
            Ok(Self { directory, path })
        }

        /// Write one stat row, creating its parent directory.
        fn write_stat(&self, relative: &str, state: char) -> io::Result<()> {
            if let Some((parent, _file)) = relative.rsplit_once('/') {
                self.directory.create_dir_all(parent)?;
            }
            self.directory
                .write(relative, format!("123 (probe) {state} 1 123 123 0 0"))
        }

        /// Remove the temporary tree.
        fn cleanup(self) -> io::Result<()> {
            let _path = self.path;
            self.directory.remove_open_dir_all()
        }
    }

    /// Fold `leader` with the thread rows already written.
    fn folded_state(proc: &FakeProc) -> ProcessState {
        live_thread_state(
            &proc.directory,
            123,
            Instant::now() + Duration::from_secs(5),
            ProcessState::new('Z'),
        )
        .expect("the fake process table should be readable")
        .expect("the fake leader should exist")
    }

    /// The state a folded thread group should report.
    enum FoldExpectation {
        /// A running thread makes the group running.
        Running,
        /// A stopped live thread makes the group stopped but live.
        Stopped,
        /// A group with no live thread is dead.
        Dead,
    }

    #[test]
    fn a_zombie_leader_folds_its_thread_states() {
        for (case, thread_state, expected) in [
            ("running", 'R', FoldExpectation::Running),
            ("stopped", 'T', FoldExpectation::Stopped),
            ("dead", 'Z', FoldExpectation::Dead),
        ] {
            let proc = FakeProc::new(case).expect("the fake tree should exist");
            proc.write_stat("123/stat", 'Z')
                .expect("the leader row should be written");
            proc.write_stat("123/task/124/stat", thread_state)
                .expect("the thread row should be written");
            let state = folded_state(&proc);

            match expected {
                FoldExpectation::Running => assert!(
                    state.is_running(),
                    "case {case}: a running thread must make the group running: {state:?}",
                ),
                FoldExpectation::Stopped => {
                    assert!(
                        state.is_stopped(),
                        "case {case}: a stopped live thread must make the group stopped: {state:?}",
                    );
                    assert!(
                        state.is_live(),
                        "case {case}: a stopped thread is still a live member: {state:?}",
                    );
                }
                FoldExpectation::Dead => assert!(
                    !state.is_live(),
                    "case {case}: a group with no live thread is dead: {state:?}",
                ),
            }
            proc.cleanup().expect("the fake tree should be removed");
        }
    }

    #[test]
    fn a_stopped_leader_folds_a_running_sibling() {
        let proc =
            FakeProc::new("stopped-leader-running-sibling").expect("the fake tree should exist");
        proc.write_stat("123/stat", 'T')
            .expect("the leader row should be written");
        proc.write_stat("123/task/124/stat", 'R')
            .expect("the running thread row should be written");
        let state = linux_process_fields(
            &proc.directory,
            123,
            Instant::now() + Duration::from_secs(5),
        )
        .expect("the fake process table should be readable")
        .expect("the fake leader should exist")
        .0;

        assert!(
            state.is_running(),
            "a running sibling must make a stopped leader's group running: {state:?}",
        );
        proc.cleanup().expect("the fake tree should be removed");
    }

    #[test]
    fn a_vanished_task_directory_is_not_confirmed_dead() {
        let proc = FakeProc::new("vanished").expect("the fake tree should exist");
        proc.write_stat("123/stat", 'Z')
            .expect("the leader row should be written");

        let error = live_thread_state(
            &proc.directory,
            123,
            Instant::now() + Duration::from_secs(5),
            ProcessState::new('Z'),
        )
        .expect_err("a vanished thread group must not be confirmed dead");

        assert!(
            error.to_string().contains("thread group disappeared"),
            "the error names the vanished thread group: {error}",
        );
        proc.cleanup().expect("the fake tree should be removed");
    }

    #[test]
    fn a_vanished_leader_is_absent() {
        let proc = FakeProc::new("absent").expect("the fake tree should exist");

        let state = live_thread_state(
            &proc.directory,
            123,
            Instant::now() + Duration::from_secs(5),
            ProcessState::new('Z'),
        )
        .expect("the fake process table should be readable");

        assert!(
            state.is_none(),
            "a leader that vanished during the scan is absent, not dead",
        );
        proc.cleanup().expect("the fake tree should be removed");
    }
}
