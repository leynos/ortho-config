//! Regressions for spawner-time binding of the Windows root.
//!
//! The spawner runs after every `pre_spawn` hook and before any `post_spawn`
//! or `wrap_child` hook. These cases prove that an earlier `post_spawn` hook
//! cannot replace the raw child before binding, that a later `pre_spawn`
//! wrapper cannot clear `CREATE_SUSPENDED`, and that a failing earlier
//! `post_spawn` hook leaves no running root outside the job.

use super::heartbeat::{self, HeartbeatDirectory};
use super::{
    BOUND, NESTED_HEARTBEAT_VARIABLE, NESTED_PROBE, process_is_active, wait_until_inactive,
};
use crate::tree::RootHandle;
use crate::tree::configure;
use crate::tree::control::ProcessId;
use crate::tree::spawn;
use crate::tree::threads::resume_root_threads;
use process_wrap::std::{ChildWrapper, CommandWrap, CommandWrapper};
use std::io;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// A wrapper registered before tree ownership that replaces the raw child.
#[derive(Debug)]
struct ReplacingPostSpawn {
    /// The unrelated child substituted in its place.
    substitute: Option<Child>,
    /// Receives the raw child displaced by the substitution.
    displaced: Arc<Mutex<Option<Child>>>,
    /// Receives the raw child's identifier before the substitution.
    real_pid: Arc<AtomicU32>,
}

impl CommandWrapper for ReplacingPostSpawn {
    fn post_spawn(
        &mut self,
        _command: &mut Command,
        child: &mut Child,
        _core: &CommandWrap,
    ) -> io::Result<()> {
        let substitute = self
            .substitute
            .take()
            .ok_or_else(|| io::Error::other("the replacing hook ran twice"))?;
        self.real_pid.store(child.id(), Ordering::Release);
        let mut slot = self
            .displaced
            .lock()
            .map_err(|_| io::Error::other("the displaced child slot was poisoned"))?;
        // Take the raw handle as a hostile wrapper would, without waiting for
        // it: the spawner already bound and resumed that process, so it keeps
        // running in the job until the test's teardown closes the job.
        *slot = Some(std::mem::replace(child, substitute));
        Ok(())
    }
}

/// A wrapper that replaces the command's creation flags in `pre_spawn`.
#[derive(Debug)]
struct UnsuspendingFlags;

impl CommandWrapper for UnsuspendingFlags {
    fn pre_spawn(&mut self, command: &mut Command, _core: &CommandWrap) -> io::Result<()> {
        // `Command::creation_flags` replaces all earlier flags, so a wrapper
        // that sets its own bits after `configure` would clear the owner's
        // `CREATE_SUSPENDED` unless the spawner reapplies it.
        command.creation_flags(CREATE_NO_WINDOW.0);
        Ok(())
    }
}

/// A wrapper registered before tree ownership whose post-spawn hook fails.
#[derive(Debug)]
struct FailingPostSpawn;

impl CommandWrapper for FailingPostSpawn {
    fn post_spawn(
        &mut self,
        _command: &mut Command,
        _child: &mut Child,
        _core: &CommandWrap,
    ) -> io::Result<()> {
        Err(io::Error::other("injected post-spawn hook failure"))
    }
}

/// A heartbeat probe command for the spawn regressions.
fn heartbeat_command(heartbeat_path: &std::path::Path) -> Command {
    let executable = std::env::current_exe().expect("the test binary should have a path");
    let mut command = Command::new(executable);
    command
        .args(["--ignored", "--exact", "--quiet", NESTED_PROBE])
        .env(NESTED_HEARTBEAT_VARIABLE, heartbeat_path)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// Confirm teardown refuses the substituted child and both processes stay alive.
fn assert_teardown_refused(
    supervisor: &super::super::Supervisor,
    child: &mut dyn ChildWrapper,
    spawned_root: u32,
    substitute_pid: u32,
) {
    let error = supervisor
        .terminate(child, BOUND)
        .expect_err("the substituted child must not direct teardown at the bound root");
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidInput,
        "the mismatched child must be refused: {error}",
    );
    assert!(
        process_is_active(spawned_root).expect("the bound root should be observable"),
        "the bound root must still be running after the refused teardown",
    );
    assert!(
        process_is_active(substitute_pid).expect("the substitute should be observable"),
        "the unrelated substitute must still be running after the refused teardown",
    );
}

/// The owners of a spawned tree that keep its Job Object alive.
struct BoundTree {
    /// The child wrapper returned by the spawn.
    child: Box<dyn ChildWrapper>,
    /// The supervisor that recorded the bound root.
    supervisor: super::super::Supervisor,
    /// The command wrapper that owns the job handle.
    wrapped: CommandWrap,
}

/// Close the tree owners, confirm the bound root stopped, and reap it.
fn close_job_and_reap_root(tree: BoundTree, displaced: &Mutex<Option<Child>>, spawned_root: u32) {
    drop(tree.child);
    drop(tree.supervisor);
    drop(tree.wrapped);
    wait_until_inactive(spawned_root, BOUND)
        .expect("the bound root should stop when the last job handle closes");
    let mut displaced_root = displaced
        .lock()
        .expect("the displaced child slot should not be poisoned")
        .take()
        .expect("the replacing hook should have displaced the raw child");
    let _status = displaced_root
        .wait()
        .expect("the displaced raw child should be reaped once its job closes");
}

/// An earlier `post_spawn` hook cannot replace the child the job binds.
///
/// The hook swaps the raw child for a long-running substitute after the
/// spawner returned the real root. Binding has already happened, so the
/// retained handle and recorded identifier name the root the spawner started,
/// teardown terminates that root, and the substitute is left untouched.
#[test]
fn an_earlier_post_spawn_hook_cannot_replace_the_bound_root() {
    let directory = HeartbeatDirectory::new().expect("the heartbeat directory should be created");
    let root_heartbeat = directory.file("root");
    let substitute_heartbeat = directory.file("substitute");
    let substitute = super::forged_tests::spawn_heartbeat_probe(
        NESTED_HEARTBEAT_VARIABLE,
        &substitute_heartbeat,
    );
    let substitute_pid = substitute.id();
    let _substitute_before = heartbeat::wait_for_two_growths(&substitute_heartbeat, 0, BOUND)
        .expect("the substitute probe should be running before the replacing spawn");
    let real_pid = Arc::new(AtomicU32::new(0));
    let displaced = Arc::new(Mutex::new(None));
    let mut wrapped = CommandWrap::from(heartbeat_command(&root_heartbeat));
    wrapped.wrap(ReplacingPostSpawn {
        substitute: Some(substitute),
        displaced: Arc::clone(&displaced),
        real_pid: Arc::clone(&real_pid),
    });
    let supervisor = configure(&mut wrapped);
    let mut child = spawn(&mut wrapped, &supervisor)
        .expect("the spawn should bind the root before the replacing hook runs");
    let spawned_root = real_pid.load(Ordering::Acquire);
    assert_ne!(
        spawned_root, 0,
        "the replacing hook should have observed the raw child",
    );
    let recorded = supervisor
        .root
        .lock()
        .expect("the root slot should not be poisoned")
        .as_ref()
        .map(RootHandle::pid)
        .expect("the spawn should record a bound root");
    assert_eq!(
        recorded, spawned_root,
        "the recorded root must be the spawned child, not the post_spawn replacement",
    );
    let _root_after = heartbeat::wait_for_two_growths(&root_heartbeat, 0, BOUND)
        .expect("the bound root must be resumed by the spawner and keep beating");
    let _substitute_after = heartbeat::wait_for_two_growths(&substitute_heartbeat, 0, BOUND)
        .expect("the substitute must keep beating until explicitly terminated");
    assert_teardown_refused(&supervisor, child.as_mut(), spawned_root, substitute_pid);
    close_job_and_reap_root(
        BoundTree {
            child,
            supervisor,
            wrapped,
        },
        &displaced,
        spawned_root,
    );
    assert!(
        process_is_active(substitute_pid).expect("the substitute should be observable"),
        "the unrelated substitute must still be running after the job closes",
    );
    super::forged_inner_tests::terminate_process(substitute_pid);
    wait_until_inactive(substitute_pid, BOUND)
        .expect("the substitute should stop once explicitly terminated");
}

/// A later `pre_spawn` wrapper cannot clear `CREATE_SUSPENDED`.
///
/// The wrapper registered after [`configure`] sets the command's creation
/// flags to `CREATE_NO_WINDOW` alone, which replaces the owner's suspended
/// flags. The spawner must run after it and reapply `CREATE_SUSPENDED`, so the
/// root starts suspended, is bound, and is resumed as a running tree; the
/// caller's extra flag is superseded by the enforced suspension.
#[test]
fn a_later_creation_flags_wrapper_cannot_clear_suspension() {
    let directory = HeartbeatDirectory::new().expect("the heartbeat directory should be created");
    let root_heartbeat = directory.file("root");
    let mut wrapped = CommandWrap::from(heartbeat_command(&root_heartbeat));
    let supervisor = configure(&mut wrapped);
    // The later wrapper replaces the command's creation flags with
    // `CREATE_NO_WINDOW` alone, which would clear `CREATE_SUSPENDED`.
    wrapped.wrap(UnsuspendingFlags);
    let child = spawn(&mut wrapped, &supervisor)
        .expect("the spawner must reapply suspension despite the later wrapper");
    let _after = heartbeat::wait_for_two_growths(&root_heartbeat, 0, BOUND)
        .expect("the bound root must be resumed and keep beating");
    let recorded = supervisor
        .root
        .lock()
        .expect("the root slot should not be poisoned")
        .as_ref()
        .map(RootHandle::pid)
        .expect("the spawn should record a bound root");
    assert_ne!(recorded, 0, "the recorded root identifier should be valid");
    drop(child);
    drop(supervisor);
    drop(wrapped);
    wait_until_inactive(recorded, BOUND)
        .expect("the bound root should stop when the last job handle closes");
}

/// A failing earlier `post_spawn` hook leaves no running root.
///
/// The hook fails after the spawner bound and resumed the root. The spawn must
/// report the hook error, and the bound root must have exited with its job
/// empty rather than surviving because the raw child was dropped unkilled.
#[test]
fn a_failing_post_spawn_hook_terminates_the_bound_root() {
    let directory = HeartbeatDirectory::new().expect("the heartbeat directory should be created");
    let root_heartbeat = directory.file("root");
    let mut wrapped = CommandWrap::from(heartbeat_command(&root_heartbeat));
    wrapped.wrap(FailingPostSpawn);
    let supervisor = configure(&mut wrapped);
    let error = spawn(&mut wrapped, &supervisor).expect_err("the failing hook must fail the spawn");
    assert!(
        error
            .to_string()
            .contains("injected post-spawn hook failure"),
        "the spawn error should retain the hook failure: {error}",
    );
    let recorded = supervisor
        .root
        .lock()
        .expect("the root slot should not be poisoned")
        .as_ref()
        .map(RootHandle::pid)
        .expect("the spawner should have bound the root before the hook failed");
    wait_until_inactive(recorded, BOUND)
        .expect("the bound root must be terminated before the spawn returns");
    drop(supervisor);
    drop(wrapped);
}

/// A command configured with another supervisor is refused before spawning.
#[test]
fn spawn_refuses_a_command_configured_with_another_supervisor() {
    let directory = HeartbeatDirectory::new().expect("the heartbeat directory should be created");
    let root_heartbeat = directory.file("root");
    let mut wrapped = CommandWrap::from(heartbeat_command(&root_heartbeat));
    let owner = configure(&mut wrapped);
    let foreign = super::super::Supervisor::new();
    let error = spawn(&mut wrapped, &foreign)
        .expect_err("a supervisor that did not configure the command must refuse");
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidInput,
        "the refusal is invalid input: {error}",
    );
    assert!(
        error
            .to_string()
            .contains("must be spawned through the configured Supervisor"),
        "the refusal names the configuration requirement: {error}",
    );
    assert!(
        supervisor_state_is_empty(&foreign),
        "a refused foreign spawn must not leave a job or root",
    );
    assert!(
        supervisor_state_is_empty(&owner),
        "the owning supervisor must not record a job or root for a refused spawn",
    );
}

/// A direct `CommandWrap::spawn` with a failing hook leaves no root.
///
/// `wrap_child` never runs when a `post_spawn` hook fails, so the configured
/// owner must refuse the direct spawn in `pre_spawn` before a job is created or
/// a suspended root starts. The failing hook is registered first, so it would
/// run if `pre_spawn` allowed the spawn to proceed.
#[test]
fn a_direct_spawn_with_a_failing_hook_leaves_no_root() {
    let directory = HeartbeatDirectory::new().expect("the heartbeat directory should be created");
    let root_heartbeat = directory.file("root");
    let mut wrapped = CommandWrap::from(heartbeat_command(&root_heartbeat));
    wrapped.wrap(FailingPostSpawn);
    let supervisor = configure(&mut wrapped);
    let error = wrapped
        .spawn()
        .expect_err("a direct spawn must be refused before any hook can run");
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidInput,
        "the refusal is invalid input: {error}",
    );
    assert!(
        error
            .to_string()
            .contains("must be spawned through the configured Supervisor"),
        "the refusal names the required spawn route: {error}",
    );
    assert!(
        supervisor_state_is_empty(&supervisor),
        "the refused direct spawn must not create a job or bind a root",
    );
    assert_eq!(
        heartbeat::length(&root_heartbeat).expect("the heartbeat should be readable"),
        0,
        "no root process should have started and beaten",
    );
    drop(supervisor);
    drop(wrapped);
}

/// Whether a supervisor holds neither a job nor a recorded root.
///
/// A refused spawn must not create the Job Object or start a child, so both
/// shared slots must still be empty.
fn supervisor_state_is_empty(supervisor: &super::super::Supervisor) -> bool {
    supervisor
        .job
        .lock()
        .expect("the job slot should not be poisoned")
        .is_none()
        && supervisor
            .root
            .lock()
            .expect("the root slot should not be poisoned")
            .is_none()
}

/// A root that was not suspended cannot be resumed as a supervised root.
#[test]
fn resuming_a_running_root_is_refused() {
    let mut running = Command::new("ping")
        .args(["-n", "60", "127.0.0.1"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the running probe should start");
    let root = running.id();
    let error = resume_root_threads(ProcessId::new(root))
        .expect_err("resuming an already-running root must be refused");
    assert!(
        error.to_string().contains("was not suspended"),
        "the refusal should name the missing suspension: {error}",
    );
    let _kill = running.kill();
    let _wait = running.wait();
    wait_until_inactive(root, BOUND).expect("the probe should stop once killed");
}
