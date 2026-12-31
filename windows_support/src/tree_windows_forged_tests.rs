//! Forged-wrapper regressions for Windows teardown confirmation.
//!
//! A safe `ChildWrapper` implementation can override `id` and `try_wait` to
//! report the recorded root PID and a fabricated exit status. The supervisor
//! must confirm from the root process handle retained at spawn, so a forged
//! wrapper cannot release a lease while the real root is alive.

use super::{BOUND, process_is_active, wait_until_inactive};
use crate::tree::RootHandle;
use crate::tree::configure;
use process_wrap::std::ChildWrapper;
use std::io;
use std::process::{Command, Stdio};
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

/// A forged wrapper cannot confirm teardown while the real root is alive.
///
/// A safe `ChildWrapper` can override `id` and `try_wait` to report the
/// recorded root PID and an exit status. The supervisor must confirm from the
/// root handle it retained at spawn, so a teardown whose job is already empty
/// must time out while that handle has not signalled.
#[test]
fn a_forged_wrapper_cannot_fake_root_exit() {
    let mut sleeper = Command::new("ping")
        .args(["-n", "60", "127.0.0.1"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the sleeper should start");
    let root = sleeper.id();
    let retained = std::os::windows::io::AsHandle::as_handle(&sleeper)
        .try_clone_to_owned()
        .expect("the sleeper's process handle should be duplicable");

    let mut donor_command = Command::new("cmd");
    donor_command.args(["/C", "exit"]);
    let mut donor_wrap = process_wrap::std::CommandWrap::from(donor_command);
    let donor = configure(&mut donor_wrap);
    let mut donor_child = donor_wrap.spawn().expect("the donor child should start");
    let _status = donor_child.wait();
    drop(donor_child);

    let mut forged = ForgedExitedChild { pid: root };
    let supervisor = super::super::Supervisor {
        job: donor.job.clone(),
        root: Arc::new(Mutex::new(Some(RootHandle::new(root, retained)))),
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
    let _kill = sleeper.kill();
    let _wait = sleeper.wait();
    wait_until_inactive(root, BOUND).expect("the sleeper should stop after being killed");
    drop(supervisor);
    drop(donor);
    drop(donor_wrap);
}
