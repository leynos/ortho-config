//! Regressions for invocation-specific spawn leases on Windows.
//!
//! A supervisor's job slot cannot prove that a command belongs to it. After
//! one configured spawn, an unconfigured `CommandWrap` handed the same
//! supervisor must be refused before a process starts or the recorded root is
//! replaced, and a second spawn through the same configured command must also
//! be refused.

use super::heartbeat::{self, HeartbeatDirectory};
use super::{BOUND, NESTED_HEARTBEAT_VARIABLE, NESTED_PROBE, process_is_active};
use crate::tree::RootHandle;
use crate::tree::configure;
use crate::tree::spawn;
use process_wrap::std::{CommandWrap, CommandWrapper};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

/// Build a heartbeat probe command for `heartbeat_path`.
fn heartbeat_command(heartbeat_path: &Path) -> Command {
    let executable = std::env::current_exe().expect("the test binary should have a path");
    let mut command = Command::new(executable);
    command
        .args(["--ignored", "--exact", "--quiet", NESTED_PROBE])
        .env(NESTED_HEARTBEAT_VARIABLE, heartbeat_path)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// The recorded root PID of `supervisor`, or `None`.
fn recorded_root(supervisor: &super::super::Supervisor) -> Option<u32> {
    supervisor
        .root
        .lock()
        .expect("the root slot should not be poisoned")
        .as_ref()
        .map(RootHandle::pid)
}

/// A configured root and the supervisor that owns it.
struct BoundRoot {
    /// The command wrapper that owns the job handle.
    wrapped: CommandWrap,
    /// The supervisor that recorded the root.
    supervisor: super::super::Supervisor,
    /// The spawned child wrapper.
    child: Box<dyn process_wrap::std::ChildWrapper>,
    /// The root's process identifier.
    pid: u32,
    /// The root's heartbeat file.
    heartbeat: PathBuf,
    /// The root's heartbeat length after its first two beats.
    before: u64,
    /// Removes the heartbeat directory after the tree owners drop.
    directory: HeartbeatDirectory,
}

impl BoundRoot {
    /// Spawn one configured probe and wait for its first heartbeat growth.
    fn spawn() -> Self {
        let directory =
            HeartbeatDirectory::new().expect("the heartbeat directory should be created");
        let heartbeat = directory.file("root");
        let mut wrapped = CommandWrap::from(heartbeat_command(&heartbeat));
        let supervisor = configure(&mut wrapped);
        let child = spawn(&mut wrapped, &supervisor)
            .expect("the configured command should spawn through its supervisor");
        let pid = child.id();
        let before = heartbeat::wait_for_two_growths(&heartbeat, 0, BOUND)
            .expect("the bound root should start beating");
        assert_eq!(
            recorded_root(&supervisor),
            Some(pid),
            "the supervisor should record the configured root",
        );
        Self {
            wrapped,
            supervisor,
            child,
            pid,
            heartbeat,
            before,
            directory,
        }
    }

    /// Assert the recorded root is still this root and still beating.
    fn assert_preserved(&self, when: &str) {
        assert_eq!(
            recorded_root(&self.supervisor),
            Some(self.pid),
            "the recorded root must stay unchanged {when}",
        );
        assert!(
            process_is_active(self.pid).expect("the bound root should be observable"),
            "the bound root must still be running {when}",
        );
        let grown = heartbeat::wait_for_two_growths(&self.heartbeat, self.before, BOUND);
        assert!(
            grown.is_ok(),
            "the bound root must keep beating {when}: {grown:?}",
        );
    }
}

/// An unconfigured command cannot reuse a supervisor that already owns a tree.
#[test]
fn an_unconfigured_command_cannot_reuse_a_supervisor_with_a_bound_root() {
    let mut root = BoundRoot::spawn();
    let intruder_heartbeat = root.directory.file("intruder");
    let mut wrapped_intruder = CommandWrap::from(heartbeat_command(&intruder_heartbeat));
    let error = spawn(&mut wrapped_intruder, &root.supervisor)
        .expect_err("an unconfigured command must not reuse a supervisor with a bound root");
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidInput,
        "the refusal is invalid input: {error}",
    );
    assert!(
        error
            .to_string()
            .contains("must be configured with this Supervisor"),
        "the refusal names the configuration requirement: {error}",
    );
    assert_eq!(
        heartbeat::length(&intruder_heartbeat).expect("the intruder heartbeat should be readable"),
        0,
        "no process should start for the refused unconfigured command",
    );
    root.assert_preserved("after the refused unconfigured spawn");

    let second_error = spawn(&mut root.wrapped, &root.supervisor)
        .expect_err("a configured command must not spawn a second tree");
    assert_eq!(
        second_error.kind(),
        io::ErrorKind::Other,
        "the second spawn refusal is an ownership error: {second_error}",
    );
    assert!(
        second_error
            .to_string()
            .contains("already owns a Job Object"),
        "the refusal names the existing job ownership: {second_error}",
    );
    root.assert_preserved("after the refused second spawn");

    let _status = root
        .supervisor
        .terminate(root.child.as_mut(), BOUND)
        .expect("the bound root should terminate cleanly after the refused spawns");
}

/// An unconfigured command whose hook re-entrantly spawns a configured one.
#[derive(Debug)]
struct ReentrantSpawn {
    /// The command configured with the supervisor under test.
    configured: Arc<Mutex<CommandWrap>>,
    /// Receives the inner spawn's error kind.
    inner_error: Arc<Mutex<Option<io::ErrorKind>>>,
}

impl CommandWrapper for ReentrantSpawn {
    fn pre_spawn(&mut self, _command: &mut Command, _core: &CommandWrap) -> io::Result<()> {
        let mut configured = self
            .configured
            .lock()
            .expect("the configured wrapper should not be poisoned");
        let inner = configured
            .spawn_with(|_| Err(io::Error::other("the inner spawner deliberately fails")));
        let kind = inner.err().map(|error| error.kind());
        *self
            .inner_error
            .lock()
            .expect("the inner error slot should not be poisoned") = kind;
        Ok(())
    }
}

/// A re-entrant spawn through another command cannot lend its acknowledgement.
#[test]
fn a_reentrant_spawn_cannot_acknowledge_an_unconfigured_command() {
    let directory = HeartbeatDirectory::new().expect("the heartbeat directory should be created");
    let configured_heartbeat = directory.file("configured");
    let intruder_heartbeat = directory.file("intruder");
    let mut configured_wrap = CommandWrap::from(heartbeat_command(&configured_heartbeat));
    let supervisor = configure(&mut configured_wrap);
    let configured = Arc::new(Mutex::new(configured_wrap));
    let inner_error = Arc::new(Mutex::new(None));
    let mut wrapped_intruder = CommandWrap::from(heartbeat_command(&intruder_heartbeat));
    wrapped_intruder.wrap(ReentrantSpawn {
        configured: Arc::clone(&configured),
        inner_error: Arc::clone(&inner_error),
    });
    let result = spawn(&mut wrapped_intruder, &supervisor);
    let error = match result {
        Err(error) => error,
        Ok(mut child) => {
            let _terminate = supervisor.terminate(child.as_mut(), BOUND);
            panic!("an unconfigured command reused a supervisor through its hook");
        }
    };
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidInput,
        "the refusal is invalid input: {error}",
    );
    let inner_kind = *inner_error
        .lock()
        .expect("the inner error slot should not be poisoned");
    assert_eq!(
        inner_kind,
        Some(io::ErrorKind::InvalidInput),
        "the re-entrant owner must refuse the foreign hook chain: {inner_kind:?}",
    );
    assert_eq!(
        heartbeat::length(&intruder_heartbeat).expect("the intruder heartbeat should be readable"),
        0,
        "no process should start for the refused re-entrant spawn",
    );
    assert!(
        supervisor
            .job
            .lock()
            .expect("the job slot should not be poisoned")
            .is_none(),
        "a refused re-entrant spawn must not leave a job",
    );
    assert!(
        recorded_root(&supervisor).is_none(),
        "a refused re-entrant spawn must not record a root",
    );
    drop(wrapped_intruder);
    drop(configured);
    drop(supervisor);
    drop(directory);
}
