//! Forged-wrapper regressions for Windows root identity and confirmation.
//!
//! A safe `ChildWrapper` implementation can override `id` and `try_wait` to
//! report another process's identifier and a fabricated exit status, and the
//! sibling module covers a wrapper that substitutes another child through
//! `inner`. The supervisor must bind the job, the retained root handle and the
//! recorded identifier to the child the spawner returned before any wrapper
//! runs, so a forged wrapper can neither release a lease while the real root
//! is alive nor direct thread resumption, teardown or the job at an unrelated
//! process.

use super::heartbeat::{self, HeartbeatDirectory};
use super::{
    BOUND, NESTED_HEARTBEAT_VARIABLE, NESTED_PROBE, process_is_active, wait_until_inactive,
};
use crate::tree::RootHandle;
use crate::tree::configure;
use process_wrap::std::{ChildWrapper, CommandWrapper};
use std::io;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// A wrapper that reports the recorded root PID and a fabricated exit.
#[derive(Debug)]
struct ForgedExitedChild {
    /// The root identifier the wrapper claims to own.
    pid: u32,
}

impl ChildWrapper for ForgedExitedChild {
    fn inner(&self) -> &dyn ChildWrapper {
        self
    }

    fn inner_mut(&mut self) -> &mut dyn ChildWrapper {
        self
    }

    fn into_inner(self: Box<Self>) -> Box<dyn ChildWrapper> {
        self
    }

    fn id(&self) -> u32 {
        self.pid
    }

    fn try_wait(&mut self) -> io::Result<Option<std::process::ExitStatus>> {
        Ok(Some(std::os::windows::process::ExitStatusExt::from_raw(0)))
    }
}

/// A command wrapper registered before tree ownership that forges `id`.
#[derive(Debug)]
struct ForgedRootIdentity {
    /// The unrelated process identifier the wrapper claims to own.
    fake_pid: u32,
}

impl CommandWrapper for ForgedRootIdentity {
    fn wrap_child(
        &mut self,
        child: Box<dyn ChildWrapper>,
        _core: &process_wrap::std::CommandWrap,
    ) -> io::Result<Box<dyn ChildWrapper>> {
        Ok(Box::new(ForgedSpawnedChild {
            child,
            fake_pid: self.fake_pid,
        }))
    }
}

/// A spawned child whose identifier is forged while delegation stays real.
#[derive(Debug)]
struct ForgedSpawnedChild {
    /// The real child wrapper underneath the forged identifier.
    child: Box<dyn ChildWrapper>,
    /// The unrelated process identifier the wrapper claims to own.
    fake_pid: u32,
}

impl ChildWrapper for ForgedSpawnedChild {
    fn inner(&self) -> &dyn ChildWrapper {
        self.child.as_ref()
    }

    fn inner_mut(&mut self) -> &mut dyn ChildWrapper {
        self.child.as_mut()
    }

    fn into_inner(self: Box<Self>) -> Box<dyn ChildWrapper> {
        self.child
    }

    fn id(&self) -> u32 {
        self.fake_pid
    }
}

/// Spawn an ignored heartbeat probe through a fresh command wrapper.
pub(super) fn spawn_heartbeat_probe(
    env_variable: &str,
    path: &std::path::Path,
) -> std::process::Child {
    let executable = std::env::current_exe().expect("the test binary should have a path");
    let mut command = Command::new(executable);
    command
        .args(["--ignored", "--exact", "--quiet", NESTED_PROBE])
        .env(env_variable, path)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command.spawn().expect("the heartbeat probe should start")
}

/// Kill and reap the sleeper even when an assertion unwinds.
struct SleeperGuard(Option<Child>);

impl SleeperGuard {
    /// Take ownership of a spawned sleeper.
    fn new(child: Child) -> Self {
        Self(Some(child))
    }

    /// Kill the sleeper and wait for it to exit, releasing it once.
    fn stop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _kill = child.kill();
            let _wait = child.wait();
        }
    }
}

impl Drop for SleeperGuard {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A forged wrapper cannot confirm teardown while the real root is alive.
///
/// A safe `ChildWrapper` can override `id` and `try_wait` to report the
/// recorded root PID and an exit status. The supervisor must confirm from the
/// root handle it retained at spawn, so a teardown whose job is already empty
/// must time out while that handle has not signalled.
#[test]
fn a_forged_wrapper_cannot_fake_root_exit() {
    let sleeper = Command::new("ping")
        .args(["-n", "60", "127.0.0.1"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the sleeper should start");
    let root = sleeper.id();
    let retained = std::os::windows::io::AsHandle::as_handle(&sleeper)
        .try_clone_to_owned()
        .expect("the sleeper's process handle should be duplicable");
    let mut sleeper_guard = SleeperGuard::new(sleeper);

    let mut donor_command = Command::new("cmd");
    donor_command.args(["/C", "exit"]);
    let mut donor_wrap = process_wrap::std::CommandWrap::from(donor_command);
    let donor = configure(&mut donor_wrap);
    let mut donor_child =
        crate::tree::spawn(&mut donor_wrap, &donor).expect("the donor child should start");
    let _status = donor_child.wait();
    drop(donor_child);

    let mut forged = ForgedExitedChild { pid: root };
    let supervisor = super::super::Supervisor {
        job: donor.job.clone(),
        root: Arc::new(Mutex::new(Some(RootHandle::new(root, retained)))),
        spawn_lease: Arc::default(),
        termination_requested: Arc::new(AtomicBool::new(false)),
    };
    let error = supervisor
        .terminate(&mut forged, Duration::from_secs(2))
        .expect_err("a forged exit must not confirm while the real root is alive");
    assert_eq!(
        error.kind(),
        io::ErrorKind::TimedOut,
        "the unconfirmed teardown must time out: {error}",
    );
    assert!(
        process_is_active(root).expect("the sleeper should be observable"),
        "the sleeper must still be running after the forged confirmation attempt",
    );
    sleeper_guard.stop();
    wait_until_inactive(root, BOUND).expect("the sleeper should stop after being killed");
    drop(supervisor);
    drop(donor);
    drop(donor_wrap);
}

/// A spawned forged-identity tree and the identifiers needed to check it.
pub(super) struct ForgedSpawn {
    /// The spawned child wrapper, which reports the forged identifier.
    pub(super) child: Box<dyn ChildWrapper>,
    /// The supervisor that records the root at spawn.
    pub(super) supervisor: super::super::Supervisor,
    /// The command wrapper that owns the job handle.
    pub(super) wrapped: process_wrap::std::CommandWrap,
    /// The root identifier the supervisor recorded.
    pub(super) recorded: Option<u32>,
    /// The probe's heartbeat file.
    pub(super) heartbeat: std::path::PathBuf,
}

/// Spawn a heartbeat probe behind an earlier command wrapper.
pub(super) fn spawn_with_wrapper<W>(earlier: W, heartbeat_path: &std::path::Path) -> ForgedSpawn
where
    W: CommandWrapper + 'static,
{
    let executable = std::env::current_exe().expect("the test binary should have a path");
    let mut command = Command::new(executable);
    command
        .args(["--ignored", "--exact", "--quiet", NESTED_PROBE])
        .env(NESTED_HEARTBEAT_VARIABLE, heartbeat_path)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut wrapped = process_wrap::std::CommandWrap::from(command);
    wrapped.wrap(earlier);
    let supervisor = configure(&mut wrapped);
    let child = crate::tree::spawn(&mut wrapped, &supervisor)
        .expect("the forged wrapper should still spawn");
    let recorded = supervisor
        .root
        .lock()
        .expect("the root slot should not be poisoned")
        .as_ref()
        .map(RootHandle::pid);
    ForgedSpawn {
        child,
        supervisor,
        wrapped,
        recorded,
        heartbeat: heartbeat_path.to_path_buf(),
    }
}

/// A wrapper registered before tree ownership cannot forge the root identity.
///
/// The wrapper registered before [`configure`] reports an unrelated process
/// identifier. The adapter must read the root identifier from the spawn's own
/// handle, so the actual root is resumed and keeps running, the unrelated
/// process is left untouched, and teardown refuses the mismatched wrapper
/// instead of signalling the named process.
#[test]
fn an_earlier_forged_wrapper_cannot_misdirect_root_resumption() {
    let directory = HeartbeatDirectory::new().expect("the heartbeat directory should be created");
    let unrelated_heartbeat = directory.file("unrelated");
    let mut unrelated = spawn_heartbeat_probe(NESTED_HEARTBEAT_VARIABLE, &unrelated_heartbeat);
    let unrelated_pid = unrelated.id();
    let _unrelated_before = heartbeat::wait_for_two_growths(&unrelated_heartbeat, 0, BOUND)
        .expect("the unrelated probe should be running before the forged spawn");
    let root_heartbeat = directory.file("root");
    let mut spawned = spawn_with_wrapper(
        ForgedRootIdentity {
            fake_pid: unrelated_pid,
        },
        &root_heartbeat,
    );
    let actual_root = spawned
        .child
        .try_inner_child()
        .expect("the spawned child should wrap a native child")
        .id();
    assert_eq!(
        spawned.recorded,
        Some(actual_root),
        "the recorded root must be the spawned process, not the forged identifier",
    );
    assert_ne!(
        spawned.recorded,
        Some(unrelated_pid),
        "the recorded root must not be the unrelated process",
    );
    let _root_after = heartbeat::wait_for_two_growths(&spawned.heartbeat, 0, BOUND)
        .expect("the actual root must be resumed and keep running");
    let _unrelated_after = heartbeat::wait_for_two_growths(&unrelated_heartbeat, 0, BOUND)
        .expect("the unrelated process must keep running untouched");
    let error = spawned
        .supervisor
        .terminate(spawned.child.as_mut(), Duration::from_secs(2))
        .expect_err("a forged root identity must not direct teardown");
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidInput,
        "the mismatched wrapper must be refused: {error}",
    );
    assert!(
        process_is_active(unrelated_pid).expect("the unrelated probe should be observable"),
        "the unrelated process must still be running after the refused teardown",
    );
    let _kill_child = spawned.child.start_kill();
    let _status = spawned.child.try_wait();
    wait_until_inactive(actual_root, BOUND)
        .expect("the actual root should stop when the job is terminated");
    let _kill_unrelated = unrelated.kill();
    let _wait_unrelated = unrelated.wait();
    let ForgedSpawn {
        child,
        supervisor,
        wrapped,
        ..
    } = spawned;
    drop(child);
    drop(supervisor);
    drop(wrapped);
}
