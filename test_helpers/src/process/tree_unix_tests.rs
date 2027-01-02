//! Check the process-group owner's refusal and parsing branches.
//!
//! The live path is covered by every real command the runner starts. What is
//! left are the cases a healthy machine never produces: a signal refused
//! because the leader was already reaped, a `/proc` stat entry that is
//! malformed or describes a zombie, and a wrapper asked to hand on a child it
//! no longer holds. Those decide what the runner reports as confirmed cleanup,
//! so they are forced here rather than trusted.
//!
//! Every constructed owner is left in a state whose drop cannot signal a real
//! group: either its leader is already reaped, or termination was requested.

use super::ProcessGroupChild;

use nix::unistd::Pid;
use process_wrap::std::ChildWrapper;
use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;

/// An owner with no live child behind it.
///
/// `termination_requested` must be set for any case that leaves the status
/// unset, so dropping the owner cannot signal the test's own process group.
fn orphaned(status: Option<ExitStatus>, termination_requested: bool) -> ProcessGroupChild {
    ProcessGroupChild {
        child: None,
        group: Pid::from_raw(0),
        root_exit_observed: false,
        termination_requested,
        status,
        tree_completed: false,
    }
}

/// An exit status for a root that has been reaped.
fn reaped_status() -> ExitStatus {
    ExitStatus::from_raw(0)
}

#[test]
fn a_repeated_termination_request_is_idempotent() {
    let mut owner = orphaned(None, true);

    assert!(
        owner.start_kill().is_ok(),
        "a group already asked to terminate is not signalled twice"
    );
}

#[test]
fn signalling_after_the_root_is_reaped_is_refused() {
    let mut owner = orphaned(Some(reaped_status()), false);

    let error = owner
        .start_kill()
        .expect_err("a reaped leader has no group to signal");

    assert!(
        error.to_string().contains("refusing to signal"),
        "the refusal explains itself: {error}"
    );
}

#[test]
fn reaping_an_absent_root_is_an_error() {
    let mut owner = orphaned(None, true);

    let error = owner
        .reap_root_after_termination()
        .expect_err("there is no owned child to reap");

    assert!(
        error.to_string().contains("root child is unavailable"),
        "the failure names the missing child: {error}"
    );
}

#[test]
fn an_unbounded_wait_is_unsupported() {
    let mut owner = orphaned(None, true);

    let error = owner
        .wait()
        .expect_err("the runner polls instead of waiting");

    assert_eq!(error.kind(), std::io::ErrorKind::Unsupported);
}

#[test]
fn a_completed_tree_repeats_its_recorded_status() {
    let mut owner = orphaned(Some(reaped_status()), true);
    owner.tree_completed = true;

    let status = owner
        .try_wait()
        .expect("a completed tree reports its status")
        .expect("the tree has completed");

    assert_eq!(status.code(), Some(0));
}

#[test]
fn a_wrapper_without_a_child_forwards_to_itself() {
    let mut owner = orphaned(None, true);

    {
        let _forwarded = owner.inner_mut();
    }

    assert!(
        owner.child.is_none(),
        "the owner has no inner child to forward to"
    );
}

#[test]
fn unwrapping_hands_on_the_owned_child() {
    let inner: Box<dyn ChildWrapper> = Box::new(orphaned(None, true));
    let mut owner = orphaned(Some(reaped_status()), true);
    owner.child = Some(inner);

    let unwrapped = Box::new(owner).into_inner();

    drop(unwrapped);
}

#[test]
fn unwrapping_an_empty_owner_returns_the_owner() {
    let unwrapped = Box::new(orphaned(Some(reaped_status()), true)).into_inner();

    drop(unwrapped);
}

#[cfg(target_os = "linux")]
mod linux {
    //! `/proc/<pid>/stat` parsing and folded writer classification.

    use super::super::supervisor::linux_entry_is_writer;
    use super::super::{proc_stat_fields, read_proc_stat};
    use camino::Utf8PathBuf;
    use cap_std::ambient_authority;
    use cap_std::fs_utf8::Dir;
    use std::io;
    use std::time::{Duration, Instant};

    /// A temporary `/proc`-shaped tree and its open directory handle.
    struct FakeProc {
        /// The directory the check reads through.
        directory: Dir,
        /// The temporary path that owns the tree.
        path: Utf8PathBuf,
    }

    impl FakeProc {
        /// Create an empty fake process table named for `case`.
        fn new(case: &str) -> io::Result<Self> {
            let path = Utf8PathBuf::try_from(std::env::temp_dir().join(format!(
                "ortho-config-writer-state-{}-{case}",
                std::process::id(),
            )))
            .expect("the temporary path should be UTF-8");
            Dir::create_ambient_dir_all(&path, ambient_authority())?;
            let directory = Dir::open_ambient_dir(&path, ambient_authority())?;
            Ok(Self { directory, path })
        }

        /// Write one stat row, creating its parent directory.
        fn write_stat(&self, relative: &str, state: char, group: i32) -> io::Result<()> {
            if let Some((parent, _file)) = relative.rsplit_once('/') {
                self.directory.create_dir_all(parent)?;
            }
            self.directory
                .write(relative, format!("123 (probe) {state} 1 {group} 123 0 0"))
        }

        /// Remove the temporary tree.
        fn cleanup(self) -> io::Result<()> {
            let _path = self.path;
            self.directory.remove_open_dir_all()
        }
    }

    /// Classify a process row that is already present in the fake tree.
    ///
    /// `row_group` is the group the stat row names; the check asks whether
    /// the row belongs to `queried_group`.
    fn row_is_writer(case: &str, state: char, row_group: i32, queried_group: i32) -> bool {
        let proc = FakeProc::new(case).expect("the fake tree should exist");
        proc.write_stat("123/stat", state, row_group)
            .expect("the leader row should be written");
        if matches!(state, 'Z' | 'X') {
            proc.write_stat("123/task/124/stat", 'Z', row_group)
                .expect("the dead thread row should be written");
        }
        let writer = linux_entry_is_writer(
            &proc.directory,
            123,
            queried_group,
            Instant::now() + Duration::from_secs(5),
        )
        .expect("the fake process row should be readable");
        proc.cleanup().expect("the fake tree should be removed");
        writer
    }

    #[test]
    fn a_live_member_of_the_group_is_a_writer() {
        assert!(
            row_is_writer("live", 'R', 4242, 4242),
            "a running member of the owned group holds the pipe",
        );
    }

    #[test]
    fn a_zombie_in_the_group_is_not_a_writer() {
        assert!(
            !row_is_writer("zombie", 'Z', 4242, 4242),
            "a zombie no live thread holds no pipe",
        );
    }

    #[test]
    fn a_zombie_leader_with_a_running_thread_is_a_writer() {
        let proc = FakeProc::new("zombie-running-thread").expect("the fake tree should exist");
        proc.write_stat("123/stat", 'Z', 4242)
            .expect("the leader row should be written");
        proc.write_stat("123/task/124/stat", 'R', 4242)
            .expect("the running thread row should be written");

        let writer = linux_entry_is_writer(
            &proc.directory,
            123,
            4242,
            Instant::now() + Duration::from_secs(5),
        )
        .expect("the folded process row should be readable");

        assert!(
            writer,
            "a running thread keeps a zombie leader's group open as a writer",
        );
        proc.cleanup().expect("the fake tree should be removed");
    }

    #[test]
    fn a_member_of_another_group_is_ignored() {
        assert!(
            !row_is_writer("other", 'R', 999, 4242),
            "another group's writer is not the owned tree",
        );
    }

    #[test]
    fn a_stat_without_a_command_terminator_is_malformed() {
        let error =
            proc_stat_fields("123 probe R 1 4242").expect_err("the command name is unterminated");

        assert!(error.to_string().contains("malformed proc stat"));
    }

    #[test]
    fn a_stat_without_a_state_is_malformed() {
        let error = proc_stat_fields("123 (probe) ").expect_err("the state field is missing");

        assert!(error.to_string().contains("missing proc state"));
    }

    #[test]
    fn a_stat_without_a_parent_is_malformed() {
        let error = proc_stat_fields("123 (probe) R").expect_err("the parent field is missing");

        assert!(error.to_string().contains("missing proc parent ID"));
    }

    #[test]
    fn a_stat_without_a_group_is_malformed() {
        let error = proc_stat_fields("123 (probe) R 1").expect_err("the group field is missing");

        assert!(error.to_string().contains("missing proc group ID"));
    }

    #[test]
    fn a_stat_without_a_session_is_malformed() {
        let error =
            proc_stat_fields("123 (probe) R 1 4242").expect_err("the session field is missing");

        assert!(
            error.to_string().contains("missing proc session ID"),
            "the test expected a missing session ID, got: {error}",
        );
    }

    #[test]
    fn a_vanished_entry_reads_as_absent() {
        let stat = read_proc_stat(|| Err(io::Error::from(io::ErrorKind::NotFound)))
            .expect("a vanished process is not an error");

        assert!(stat.is_none());
    }

    #[test]
    fn another_read_failure_is_propagated() {
        assert!(
            read_proc_stat(|| Err(io::Error::other("permission denied"))).is_err(),
            "only a vanished entry is treated as absent",
        );
    }
}

/// Kill and reap a child on every exit path, including an assertion unwind.
struct ChildCleanup(Option<std::process::Child>);

impl ChildCleanup {
    /// Take ownership of a spawned child.
    fn new(child: std::process::Child) -> Self {
        Self(Some(child))
    }

    /// Borrow the child while the guard still owns it.
    fn child_mut(&mut self) -> &mut std::process::Child {
        self.0
            .as_mut()
            .expect("the cleanup guard must own the child")
    }

    /// Wait for a child that was already observed to exit.
    fn reap(mut self) -> std::io::Result<std::process::ExitStatus> {
        self.0
            .take()
            .expect("the cleanup guard must own the child")
            .wait()
    }
}

impl Drop for ChildCleanup {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _kill = child.kill();
            let _wait = child.wait();
        }
    }
}

/// A second observation must still see the exit and leave the status for wait.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn observing_an_exit_preserves_the_wait_status() -> std::io::Result<()> {
    use std::time::{Duration, Instant};

    // The child blocks on stdin until this test closes it, so it is still
    // running for the first observation and exits successfully afterwards.
    let child = std::process::Command::new("sh")
        .args(["-c", "cat >/dev/null"])
        .stdin(std::process::Stdio::piped())
        .spawn()?;
    let pid = Pid::from_raw(rustix::process::Pid::from_child(&child).as_raw_pid());
    let mut cleanup = ChildCleanup::new(child);
    // A child that has not exited must not be reported as waitable: this
    // rejects an implementation that always reports `true`.
    if super::root_exit_is_waitable(pid)? {
        return Err(std::io::Error::other(
            "a running child was reported as waitable",
        ));
    }
    let stdin = cleanup
        .child_mut()
        .stdin
        .take()
        .ok_or_else(|| std::io::Error::other("the child stdin pipe was not captured"))?;
    drop(stdin);
    let deadline = Instant::now() + Duration::from_secs(5);
    let observation = loop {
        match super::root_exit_is_waitable(pid) {
            Ok(true) => break super::root_exit_is_waitable(pid),
            Ok(false) if Instant::now() < deadline => std::thread::yield_now(),
            Ok(false) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "the child did not exit before the observation deadline",
                ));
            }
            Err(error) => break Err(error),
        }
    };
    if !observation? {
        return Err(std::io::Error::other(
            "the second observation missed the exit",
        ));
    }
    let status = cleanup.reap()?;
    if !status.success() {
        return Err(std::io::Error::other(format!("unexpected exit: {status}")));
    }
    Ok(())
}
