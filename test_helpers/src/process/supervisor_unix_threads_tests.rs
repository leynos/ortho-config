//! The thread-group fold over a temporary `/proc`-shaped tree.
//!
//! Each case writes a leader row and zero or more thread rows into a
//! capability-scoped directory and asks the fold for the group state. No
//! real process is involved, so the running, stopped, dead, and vanished
//! distinctions are deterministic. The tree is an `rstest` fixture with a
//! drop-time cleanup, and the state matrix is exercised as `rstest` cases.
//!
//! A test that needs one fixed case name passes it to the fixture; otherwise
//! the fixture uses the running test's name, so concurrently executing cases
//! never share a directory.

use super::{ProcessState, linux_process_fields, live_thread_state};
use camino::Utf8PathBuf;
use cap_std::ambient_authority;
use cap_std::fs_utf8::Dir;
use rstest::{fixture, rstest};
use std::io;
use std::time::{Duration, Instant};

/// A temporary `/proc`-shaped tree and its open directory handle.
///
/// `cleanup` is idempotent and also runs from `Drop`; the explicit call in a
/// test is kept so a failed cleanup can be reported.
struct FakeProc {
    /// The directory the fold reads through, taken when cleanup runs.
    directory: Option<Dir>,
    /// Whether `cleanup` already removed the tree.
    cleaned: bool,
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
        Ok(Self {
            directory: Some(directory),
            cleaned: false,
        })
    }

    /// The open directory the fold reads through.
    fn directory(&self) -> &Dir {
        self.directory
            .as_ref()
            .expect("the fake tree is not cleaned up while a test reads it")
    }

    /// Write one stat row, creating its parent directory.
    fn write_stat(&self, relative: &str, state: char) -> io::Result<()> {
        if let Some((parent, _file)) = relative.rsplit_once('/') {
            self.directory().create_dir_all(parent)?;
        }
        self.directory()
            .write(relative, format!("123 (probe) {state} 1 123 123 0 0"))
    }

    /// Remove the temporary tree, reporting a cleanup failure.
    fn cleanup(&mut self) -> io::Result<()> {
        if self.cleaned {
            return Ok(());
        }
        self.cleaned = true;
        if let Some(directory) = self.directory.take() {
            directory.remove_open_dir_all()?;
        }
        Ok(())
    }
}

impl Drop for FakeProc {
    fn drop(&mut self) {
        let _cleanup_result = self.cleanup();
    }
}

/// Build a fake process table named for `case` and return it while its
/// directory is still owned by the fixture.
#[fixture]
fn fake_proc() -> FakeProc {
    let name = std::thread::current()
        .name()
        .map_or_else(|| "unnamed".to_owned(), str::to_owned);
    FakeProc::new(&name).expect("the fake tree should exist")
}

/// Fold a zombie leader with the thread rows already written.
fn folded_state(proc: &FakeProc) -> ProcessState {
    live_thread_state(
        proc.directory(),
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

#[rstest]
#[case('R', FoldExpectation::Running)]
#[case('T', FoldExpectation::Stopped)]
#[case('Z', FoldExpectation::Dead)]
fn a_zombie_leader_folds_its_thread_states(
    mut fake_proc: FakeProc,
    #[case] thread_state: char,
    #[case] expected: FoldExpectation,
) {
    fake_proc
        .write_stat("123/stat", 'Z')
        .expect("the leader row should be written");
    fake_proc
        .write_stat("123/task/124/stat", thread_state)
        .expect("the thread row should be written");
    let state = folded_state(&fake_proc);

    match expected {
        FoldExpectation::Running => assert!(
            state.is_running(),
            "a running thread must make the group running: {state:?}",
        ),
        FoldExpectation::Stopped => {
            assert!(
                state.is_stopped(),
                "a stopped live thread must make the group stopped: {state:?}",
            );
            assert!(
                state.is_live(),
                "a stopped thread is still a live member: {state:?}",
            );
        }
        FoldExpectation::Dead => assert!(
            !state.is_live(),
            "a group with no live thread is dead: {state:?}",
        ),
    }
    fake_proc
        .cleanup()
        .expect("the fake tree should be removed");
}

#[rstest]
fn a_stopped_leader_folds_a_running_sibling(mut fake_proc: FakeProc) {
    fake_proc
        .write_stat("123/stat", 'T')
        .expect("the leader row should be written");
    fake_proc
        .write_stat("123/task/124/stat", 'R')
        .expect("the running thread row should be written");
    let state = linux_process_fields(
        fake_proc.directory(),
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
    fake_proc
        .cleanup()
        .expect("the fake tree should be removed");
}

#[rstest]
fn a_vanished_task_directory_is_not_confirmed_dead(mut fake_proc: FakeProc) {
    fake_proc
        .write_stat("123/stat", 'Z')
        .expect("the leader row should be written");

    let error = live_thread_state(
        fake_proc.directory(),
        123,
        Instant::now() + Duration::from_secs(5),
        ProcessState::new('Z'),
    )
    .expect_err("a vanished thread group must not be confirmed dead");

    assert!(
        error.to_string().contains("thread group disappeared"),
        "the error names the vanished thread group: {error}",
    );
    fake_proc
        .cleanup()
        .expect("the fake tree should be removed");
}

#[rstest]
fn a_vanished_leader_is_absent(mut fake_proc: FakeProc) {
    let state = live_thread_state(
        fake_proc.directory(),
        123,
        Instant::now() + Duration::from_secs(5),
        ProcessState::new('Z'),
    )
    .expect("the fake process table should be readable");

    assert!(
        state.is_none(),
        "a leader that vanished during the scan is absent, not dead",
    );
    fake_proc
        .cleanup()
        .expect("the fake tree should be removed");
}
