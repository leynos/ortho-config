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
use process_wrap::std::CommandWrap;
use std::io;
use std::process::{Command, Stdio};

/// Build a heartbeat probe command for `heartbeat_path`.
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

/// The recorded root PID of `supervisor`, or `None`.
fn recorded_root(supervisor: &super::super::Supervisor) -> Option<u32> {
    supervisor
        .root
        .lock()
        .expect("the root slot should not be poisoned")
        .as_ref()
        .map(RootHandle::pid)
}

/// An unconfigured command cannot reuse a supervisor that already owns a tree.
#[test]
fn an_unconfigured_command_cannot_reuse_a_supervisor_with_a_bound_root() {
    let directory = HeartbeatDirectory::new().expect("the heartbeat directory should be created");
    let root_heartbeat = directory.file("root");
    let intruder_heartbeat = directory.file("intruder");
    let mut wrapped_root = CommandWrap::from(heartbeat_command(&root_heartbeat));
    let supervisor = configure(&mut wrapped_root);
    let mut root_child = spawn(&mut wrapped_root, &supervisor)
        .expect("the configured command should spawn through its supervisor");
    let root_pid = root_child.id();
    let root_before = heartbeat::wait_for_two_growths(&root_heartbeat, 0, BOUND)
        .expect("the bound root should start beating");
    assert_eq!(
        recorded_root(&supervisor),
        Some(root_pid),
        "the supervisor should record the configured root",
    );

    let mut wrapped_intruder = CommandWrap::from(heartbeat_command(&intruder_heartbeat));
    let error = spawn(&mut wrapped_intruder, &supervisor)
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
        recorded_root(&supervisor),
        Some(root_pid),
        "a refused unconfigured spawn must not replace the recorded root",
    );
    assert_eq!(
        heartbeat::length(&intruder_heartbeat).expect("the intruder heartbeat should be readable"),
        0,
        "no process should start for the refused unconfigured command",
    );
    assert!(
        process_is_active(root_pid).expect("the bound root should be observable"),
        "the bound root must still be running after the refused unconfigured spawn",
    );
    let _root_after = heartbeat::wait_for_two_growths(&root_heartbeat, root_before, BOUND)
        .expect("the bound root must keep beating after the refused unconfigured spawn");

    let second_error = spawn(&mut wrapped_root, &supervisor)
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
    assert_eq!(
        recorded_root(&supervisor),
        Some(root_pid),
        "a refused second spawn must not replace the recorded root",
    );
    let _status = supervisor
        .terminate(root_child.as_mut(), BOUND)
        .expect("the bound root should terminate cleanly after the refused spawns");
    drop(root_child);
    drop(wrapped_intruder);
    drop(wrapped_root);
    drop(supervisor);
    drop(directory);
}
