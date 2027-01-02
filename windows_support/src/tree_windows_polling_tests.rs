//! Polling regressions for a wrapper that fabricates root exit on Windows.
//!
//! `ChildWrapper::try_wait` is a safe, overridable method, and a wrapper
//! registered before tree ownership can return a fabricated exit status while
//! the real root and its descendant are still running. Polling the returned
//! child must observe the retained root handle instead: a fabricated status
//! must neither terminate the Job Object before the root exits nor become the
//! reported status.

use super::heartbeat::{self, HeartbeatDirectory};
use super::{
    BOUND, NESTED_HEARTBEAT_VARIABLE, ROOT_HEARTBEAT_VARIABLE, ROOT_PROBE, process_is_active,
    read_nested_pid, wait_until_inactive,
};
use crate::tree::configure;
use process_wrap::std::{ChildWrapper, CommandWrap, CommandWrapper};
use std::io::{self, BufReader};
use std::os::windows::process::ExitStatusExt;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A wrapper registered before tree ownership that fabricates root exit.
#[derive(Debug)]
struct ForgedTryWait;

impl CommandWrapper for ForgedTryWait {
    fn wrap_child(
        &mut self,
        child: Box<dyn ChildWrapper>,
        _core: &CommandWrap,
    ) -> io::Result<Box<dyn ChildWrapper>> {
        Ok(Box::new(ForgedTryWaitChild { child }))
    }
}

/// A spawned child whose `try_wait` always reports a fabricated success.
#[derive(Debug)]
struct ForgedTryWaitChild {
    /// The real child that keeps every other delegated behaviour.
    child: Box<dyn ChildWrapper>,
}

impl ChildWrapper for ForgedTryWaitChild {
    fn inner(&self) -> &dyn ChildWrapper {
        self.child.as_ref()
    }

    fn inner_mut(&mut self) -> &mut dyn ChildWrapper {
        self.child.as_mut()
    }

    fn into_inner(self: Box<Self>) -> Box<dyn ChildWrapper> {
        self.child
    }

    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        Ok(Some(ExitStatus::from_raw(0)))
    }
}

/// The running root probe, its nested member and the owners that keep it.
struct PolledRoot {
    /// The child wrapper returned by the spawn.
    child: Box<dyn ChildWrapper>,
    /// The supervisor that recorded the bound root.
    supervisor: super::super::Supervisor,
    /// The command wrapper that owns the job handle.
    wrapped: CommandWrap,
    /// The root probe's process identifier.
    root: u32,
    /// The nested job member's process identifier.
    nested: u32,
    /// The root probe's heartbeat file.
    root_heartbeat: std::path::PathBuf,
    /// The nested probe's heartbeat file.
    nested_heartbeat: std::path::PathBuf,
    /// Removes the heartbeat directory after every other owner has dropped.
    _heartbeat_directory: HeartbeatDirectory,
}

/// Spawn the root probe behind a wrapper that fabricates root exit.
fn spawn_forged_poll_root() -> PolledRoot {
    let executable = std::env::current_exe().expect("the test binary should have a path");
    let directory = HeartbeatDirectory::new().expect("the heartbeat directory should be created");
    let root_heartbeat = directory.file("root");
    let nested_heartbeat = directory.file("nested");
    let mut command = Command::new(executable);
    command
        .args(["--ignored", "--exact", "--quiet", "--nocapture", ROOT_PROBE])
        .env(ROOT_HEARTBEAT_VARIABLE, &root_heartbeat)
        .env(NESTED_HEARTBEAT_VARIABLE, &nested_heartbeat)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut wrapped = CommandWrap::from(command);
    wrapped.wrap(ForgedTryWait);
    let supervisor = configure(&mut wrapped);
    let mut child =
        crate::tree::spawn(&mut wrapped, &supervisor).expect("the forged wrapper should spawn");
    let root = child.id();
    let stdout = child
        .stdout()
        .take()
        .expect("the root probe should have captured stdout");
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let _send_result = sender.send(read_nested_pid(&mut reader));
    });
    let nested = receiver
        .recv_timeout(BOUND)
        .expect("the probe should report its nested PID before the bound")
        .expect("the probe should report a numeric nested PID");
    PolledRoot {
        child,
        supervisor,
        wrapped,
        root,
        nested,
        root_heartbeat,
        nested_heartbeat,
        _heartbeat_directory: directory,
    }
}

/// A fabricated `try_wait` cannot terminate the tree or supply its status.
///
/// The wrapper registered before [`configure`] reports exit status 0 on every
/// poll while the real root and its nested job member are running. Polling must
/// keep returning `None`, leave both processes running and beating, and return
/// the retained root handle's real exit code once the root has actually exited
/// and the remaining member has been terminated.
#[test]
fn a_fabricated_try_wait_cannot_terminate_or_report_the_tree() {
    let mut probe = spawn_forged_poll_root();
    let root_before = heartbeat::wait_for_two_growths(&probe.root_heartbeat, 0, BOUND)
        .expect("the real root should be running and beating");
    let nested_before = heartbeat::wait_for_two_growths(&probe.nested_heartbeat, 0, BOUND)
        .expect("the nested member should be running and beating");
    for attempt in 1..=5 {
        let polled = probe
            .child
            .try_wait()
            .expect("polling the forged child should not fail");
        assert!(
            polled.is_none(),
            "poll {attempt}: a fabricated exit must not complete the tree: {polled:?}",
        );
    }
    assert!(
        process_is_active(probe.root).expect("the root should be observable"),
        "the real root must still be running after the fabricated polls",
    );
    assert!(
        process_is_active(probe.nested).expect("the nested member should be observable"),
        "the nested member must still be running after the fabricated polls",
    );
    let _root_after = heartbeat::wait_for_two_growths(&probe.root_heartbeat, root_before, BOUND)
        .expect("the real root must keep beating after the fabricated polls");
    let _nested_after =
        heartbeat::wait_for_two_growths(&probe.nested_heartbeat, nested_before, BOUND)
            .expect("the nested member must keep beating after the fabricated polls");
    // Terminate only the root with exit code 1. The wrapper still fabricates
    // status 0, so the status reported after the job drains must come from the
    // retained root handle instead.
    super::forged_inner_tests::terminate_process(probe.root);
    wait_until_inactive(probe.root, BOUND).expect("the root should stop once terminated");
    let deadline = Instant::now() + BOUND;
    let status = loop {
        if let Some(status) = probe
            .child
            .try_wait()
            .expect("polling the exited root should not fail")
        {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "the exited root should complete the tree within {BOUND:?}",
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(
        status.code(),
        Some(1),
        "the returned status must be the retained root handle's exit code, not the fabricated 0",
    );
    wait_until_inactive(probe.nested, BOUND)
        .expect("the nested member should be terminated once the root exited");
    drop(probe.child);
    drop(probe.supervisor);
    drop(probe.wrapped);
}
