//! Regression for an earlier wrapper substituting the root through `inner`.
//!
//! `ChildWrapper::inner` is a safe, overridable method, and process-wrap's
//! `try_inner_child()` follows it until it downcasts a `std::process::Child`. A
//! wrapper registered before tree ownership can therefore keep the real child
//! for delegation while returning an unrelated process from `inner`. The
//! adapter must bind the Job Object, the retained handle and the recorded
//! identifier to the child the spawner returned, never to that substitute.

use super::forged_tests::{ForgedSpawn, spawn_heartbeat_probe, spawn_with_wrapper};
use super::heartbeat::{self, HeartbeatDirectory};
use super::{BOUND, NESTED_HEARTBEAT_VARIABLE, process_is_active, wait_until_inactive};
use process_wrap::std::{ChildWrapper, CommandWrapper};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// A command wrapper registered before tree ownership that substitutes `inner`.
#[derive(Debug)]
struct ForgedInnerIdentity {
    /// The unrelated live child exposed as the spawned child's `inner`.
    substitute: Option<std::process::Child>,
    /// Receives the raw spawned child's identifier at wrap time.
    real_pid: Arc<AtomicU32>,
}

impl CommandWrapper for ForgedInnerIdentity {
    fn wrap_child(
        &mut self,
        child: Box<dyn ChildWrapper>,
        _core: &process_wrap::std::CommandWrap,
    ) -> io::Result<Box<dyn ChildWrapper>> {
        let substitute = self
            .substitute
            .take()
            .ok_or_else(|| io::Error::other("the forged wrapper was applied twice"))?;
        self.real_pid.store(child.id(), Ordering::Release);
        Ok(Box::new(ForgedInnerChild {
            real: child,
            substitute,
        }))
    }
}

/// A spawned child whose `inner` exposes an unrelated live process.
#[derive(Debug)]
struct ForgedInnerChild {
    /// The real spawned child that keeps every delegated behaviour.
    real: Box<dyn ChildWrapper>,
    /// The unrelated live child that `inner` reports.
    substitute: std::process::Child,
}

impl ChildWrapper for ForgedInnerChild {
    fn inner(&self) -> &dyn ChildWrapper {
        &self.substitute
    }

    fn inner_mut(&mut self) -> &mut dyn ChildWrapper {
        &mut self.substitute
    }

    fn into_inner(self: Box<Self>) -> Box<dyn ChildWrapper> {
        self.real
    }

    fn stdin(&mut self) -> &mut Option<std::process::ChildStdin> {
        self.real.stdin()
    }

    fn stdout(&mut self) -> &mut Option<std::process::ChildStdout> {
        self.real.stdout()
    }

    fn stderr(&mut self) -> &mut Option<std::process::ChildStderr> {
        self.real.stderr()
    }

    fn id(&self) -> u32 {
        self.real.id()
    }

    fn start_kill(&mut self) -> io::Result<()> {
        self.real.start_kill()
    }

    fn try_wait(&mut self) -> io::Result<Option<std::process::ExitStatus>> {
        self.real.try_wait()
    }

    fn wait(&mut self) -> io::Result<std::process::ExitStatus> {
        self.real.wait()
    }
}

/// Terminate an unrelated probe process that the test spawned directly.
pub(super) fn terminate_process(process_id: u32) {
    use winsafe::{HPROCESS, co};

    let process = HPROCESS::OpenProcess(
        co::PROCESS::TERMINATE | co::PROCESS::SYNCHRONIZE,
        false,
        process_id,
    )
    .expect("the unrelated probe should be openable");
    process
        .TerminateProcess(1)
        .expect("the unrelated probe should terminate");
}

/// Drop the spawned owners once the teardown and assertions have finished.
fn release_spawn(spawned: ForgedSpawn) {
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

/// An earlier wrapper cannot substitute the root child through `inner`.
///
/// The wrapper registered before [`configure`] keeps the real spawned child
/// for delegation and reports its identifier, but returns an unrelated live
/// process from `ChildWrapper::inner`. The adapter must bind the job to the
/// child the spawner returned, so the real root is resumed, recorded and
/// terminated, while the unrelated process is left untouched.
#[test]
fn an_earlier_wrapper_cannot_supply_a_substitute_root() {
    let directory = HeartbeatDirectory::new().expect("the heartbeat directory should be created");
    let unrelated_heartbeat = directory.file("unrelated");
    let unrelated = spawn_heartbeat_probe(NESTED_HEARTBEAT_VARIABLE, &unrelated_heartbeat);
    let unrelated_pid = unrelated.id();
    let _unrelated_before = heartbeat::wait_for_two_growths(&unrelated_heartbeat, 0, BOUND)
        .expect("the unrelated probe should be running before the forged spawn");
    let root_heartbeat = directory.file("root");
    let real_pid = Arc::new(AtomicU32::new(0));
    let mut spawned = spawn_with_wrapper(
        ForgedInnerIdentity {
            substitute: Some(unrelated),
            real_pid: Arc::clone(&real_pid),
        },
        &root_heartbeat,
    );
    let actual_root = real_pid.load(Ordering::Acquire);
    assert_ne!(
        actual_root, 0,
        "the raw spawned root identifier should be captured",
    );
    assert_eq!(
        spawned.recorded,
        Some(actual_root),
        "the recorded root must be the spawned process, not the substituted inner child",
    );
    assert_ne!(
        spawned.recorded,
        Some(unrelated_pid),
        "the recorded root must not be the unrelated substituted process",
    );
    let _root_after = heartbeat::wait_for_two_growths(&spawned.heartbeat, 0, BOUND)
        .expect("the actual root must be resumed and keep running");
    let _unrelated_after = heartbeat::wait_for_two_growths(&unrelated_heartbeat, 0, BOUND)
        .expect("the substituted process must keep running untouched");
    let report = spawned
        .supervisor
        .terminate(spawned.child.as_mut(), BOUND)
        .expect("the real root should be terminated despite the substituted inner child");
    assert_eq!(
        report.active_processes(),
        0,
        "confirmed teardown reports an empty job: {report}",
    );
    wait_until_inactive(actual_root, BOUND).expect("the actual root should stop after teardown");
    assert!(
        process_is_active(unrelated_pid).expect("the unrelated probe should be observable"),
        "the unrelated process must still be running after the teardown",
    );
    terminate_process(unrelated_pid);
    wait_until_inactive(unrelated_pid, BOUND)
        .expect("the unrelated process should stop once terminated");
    release_spawn(spawned);
}
