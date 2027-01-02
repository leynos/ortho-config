//! The Windows suspension failure path.
//!
//! A suspension that cannot be confirmed must not terminate the root or close
//! the job. The regression saturates the root's suspend counts, so the
//! teardown's confirmation fails, and then proves the root and its nested
//! member stay alive until the last job owner drops.

use super::{BOUND, ROOT_PROBE, process_is_active, read_nested_pid, wait_until_inactive};
use crate::tree::configure;
use crate::tree::control::ProcessId;
use crate::tree::threads::{resume_root_threads, saturate_suspensions};
use std::io::{self, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;
#[test]
fn a_failed_suspension_keeps_the_root_and_job_alive() {
    let executable = std::env::current_exe().expect("the test binary should have a path");
    let mut command = Command::new(executable);
    command
        .args(["--ignored", "--exact", "--quiet", "--nocapture", ROOT_PROBE])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut wrapped = process_wrap::std::CommandWrap::from(command);
    let supervisor = configure(&mut wrapped);
    let mut child =
        crate::tree::spawn(&mut wrapped, &supervisor).expect("the supervised root should start");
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
    saturate_suspensions(root).expect("the root's threads should reach the suspend limit");

    let suspension_bound = Duration::from_secs(2);
    let error = supervisor
        .terminate(child.as_mut(), suspension_bound)
        .expect_err("a thread at the suspend limit cannot be suspended again");
    assert!(
        !error.to_string().is_empty(),
        "the failed suspension should carry a diagnostic",
    );
    assert!(
        process_is_active(root).expect("the root should be observable"),
        "a failed suspension must not terminate the root",
    );
    assert!(
        process_is_active(nested).expect("the nested member should be observable"),
        "a failed suspension must not terminate the tree",
    );

    drop(child);
    assert!(
        process_is_active(root).expect("the root should be observable"),
        "the supervisor must retain the job after the child wrapper is dropped",
    );
    drop(supervisor);
    assert!(
        process_is_active(root).expect("the root should be observable"),
        "the command wrapper must retain the job until the last owner drops",
    );
    drop(wrapped);
    wait_until_inactive(root, BOUND).expect("the root should be terminated by the last close");
    wait_until_inactive(nested, BOUND).expect("the nested member should be terminated too");
}

/// A successful teardown suspends the root, drains the nested tree, and
/// confirms the job is empty.
#[test]
fn a_confirmed_teardown_stops_a_running_tree() {
    let mut probe = super::spawn_heartbeat_probe();
    let root = probe.root;
    let nested = probe.nested;
    super::assert_probes_active(root, nested, "before teardown");
    let report = probe
        .supervisor
        .terminate(probe.child.as_mut(), BOUND)
        .expect("a running supervised tree should terminate within the bound");
    assert_eq!(
        report.active_processes(),
        0,
        "a confirmed teardown reports no active processes: {report}",
    );
    wait_until_inactive(root, BOUND).expect("the root should stop after teardown");
    wait_until_inactive(nested, BOUND).expect("the nested member should stop after teardown");
    drop(probe.child);
    drop(probe.supervisor);
    drop(probe.wrapped);
}

/// Teardown refuses a child whose identifier is not the recorded root.
#[test]
fn teardown_refuses_a_child_that_is_not_the_recorded_root() {
    let mut probe = super::spawn_heartbeat_probe();
    let mut other = Command::new("cmd")
        .args(["/C", "exit"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the unrelated child should start");
    let error = probe
        .supervisor
        .terminate(&mut other, BOUND)
        .expect_err("a different child must be refused before any lookup");
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidInput,
        "a mismatched child is invalid input: {error}",
    );
    assert!(
        error
            .to_string()
            .contains("does not match the supervised root"),
        "the refusal names the mismatch: {error}",
    );
    let _status = other.wait();
    let report = probe
        .supervisor
        .terminate(probe.child.as_mut(), BOUND)
        .expect("the recorded child should still be terminable");
    assert_eq!(
        report.active_processes(),
        0,
        "the matching teardown confirms an empty job: {report}",
    );
    wait_until_inactive(probe.root, BOUND).expect("the root should stop after teardown");
    wait_until_inactive(probe.nested, BOUND).expect("the nested member should stop after teardown");
    drop(probe.child);
    drop(probe.supervisor);
    drop(probe.wrapped);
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
