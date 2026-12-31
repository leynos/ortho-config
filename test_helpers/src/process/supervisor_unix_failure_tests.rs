//! Failure-path regressions for supervisor-tree teardown.
//!
//! These cases force the survivor confirmation, the single-spawn rule, and the
//! recorded-root check. They live apart from the success-path regressions so
//! each module keeps one concern.

use super::probe::WriterGuard;
use super::probe::require_marked_pid;
use super::{
    BUDGET, Command, CommandWrap, Instant, Pid, ProcessId, Sentinel, Signal, killpg,
    process_is_active, supervised_probe, wait_until_inactive, wait_until_stopped,
};
#[cfg(target_os = "linux")]
use super::{Duration, ZOMBIE_LEADER_MARKER, ZOMBIE_LEADER_PROBE, spawn_probe};
use super::{process_group_of, read_orphan_pid, spawn_isolated};
use crate::process::tree::configure;
use rstest::rstest;

/// How long the zombie-leader probe may take to reach its folded state.
#[cfg(target_os = "linux")]
const ZOMBIE_STARTUP: Duration = Duration::from_secs(30);

#[rstest]
fn an_expired_budget_reports_the_nested_group_and_leaves_the_root_stopped(
    #[from(supervised_probe)] mut probe: super::probe::SupervisedProbe,
) {
    probe.supervisor.suppress_nested_kill();
    let error = probe
        .supervisor
        .terminate(probe.child.as_mut(), BUDGET)
        .expect_err("an unsignalled nested group must be reported as a survivor");

    assert_eq!(
        error.kind(),
        std::io::ErrorKind::TimedOut,
        "an expired confirmation is a timeout: {error}",
    );
    let message = error.to_string();
    assert!(
        message.contains("nested process groups"),
        "the failure names the nested groups as survivors: {message}",
    );
    assert!(
        message.contains(&probe.writer.to_string()),
        "the failure names the surviving group {}: {message}",
        probe.writer,
    );
    wait_until_stopped(ProcessId::new(probe.root), BUDGET)
        .expect("a failed teardown must leave the root stopped");
    assert!(
        process_is_active(ProcessId::new(probe.root), Instant::now() + BUDGET)
            .expect("the stopped root should be observable"),
        "the supervisor group must not be signalled after a survivor is reported",
    );

    let raw = i32::try_from(probe.writer).expect("the writer PID fits a Unix process ID");
    killpg(Pid::from_raw(raw), Signal::SIGKILL)
        .expect("the stopped writer group should be killable");
    wait_until_inactive(ProcessId::new(probe.writer), BUDGET)
        .expect("the nested writer should be gone");
    probe.guard.disarm();
}

#[test]
fn a_configured_command_refuses_a_second_spawn() {
    let mut command = Command::new("sleep");
    command.arg("60");
    let mut wrapped = CommandWrap::from(command);
    let _supervisor = configure(&mut wrapped);
    let mut first = wrapped.spawn().expect("the first spawn should start");
    let error = wrapped
        .spawn()
        .expect_err("a second spawn through the same wrapper must be refused");
    assert!(
        error.to_string().contains("already owns a process tree"),
        "the refusal explains the single-owner rule: {error}",
    );
    let _kill = first.start_kill();
    let _status = first.try_wait();
}

#[rstest]
fn teardown_refuses_a_child_that_is_not_the_recorded_root(
    #[from(supervised_probe)] mut probe: super::probe::SupervisedProbe,
) {
    // Wait for the nested writer's readiness marker before stopping its root.
    // Otherwise the teardown can freeze the probe partway through spawning.
    let mut other = Sentinel(
        Command::new("sleep")
            .arg("60")
            .spawn()
            .expect("the unrelated child should start"),
    );
    let error = probe
        .supervisor
        .terminate(&mut other.0, BUDGET)
        .expect_err("a different child must be refused before any lookup");
    assert_eq!(
        error.kind(),
        std::io::ErrorKind::InvalidInput,
        "a mismatched child is invalid input: {error}",
    );
    assert!(
        error
            .to_string()
            .contains("does not match the supervised root"),
        "the refusal names the mismatch: {error}",
    );
    assert!(
        other
            .0
            .try_wait()
            .expect("query the unrelated child")
            .is_none(),
        "the refused teardown must leave the unrelated child running"
    );
    let report = probe
        .supervisor
        .terminate(probe.child.as_mut(), BUDGET)
        .expect("the recorded child should still be terminable");
    assert!(
        report.survivors().is_empty(),
        "the matching teardown is confirmed: {report}",
    );
    wait_until_inactive(ProcessId::new(probe.writer), BUDGET)
        .expect("the recorded writer should have exited");
    probe.guard.disarm();
}

#[test]
fn teardown_reaches_a_writer_orphaned_before_enumeration() {
    let (mut child, supervisor) = spawn_isolated().expect("the isolated probe should start");
    let root = child.id();
    let orphan = match read_orphan_pid(child.as_mut()) {
        Ok(orphan) => orphan,
        Err(error) => {
            let teardown = supervisor.terminate(child.as_mut(), BUDGET);
            panic!(
                concat!(
                    "the probe should report its orphan: {error}; ",
                    "fallback teardown: {teardown:?}",
                ),
                error = error,
                teardown = teardown,
            );
        }
    };
    let orphan_group = match process_group_of(orphan) {
        Ok(group) => group,
        Err(error) => {
            let teardown = supervisor.terminate(child.as_mut(), BUDGET);
            panic!(
                concat!(
                    "the orphan's process group should be observable: {error}; ",
                    "fallback teardown: {teardown:?}",
                ),
                error = error,
                teardown = teardown,
            );
        }
    };
    let mut guard = WriterGuard::new(orphan_group);
    // The shell that led the orphan's group exits immediately after printing
    // the PID; wait for that, so the writer is no longer reachable through
    // parent links from the probe when teardown starts.
    wait_until_inactive(ProcessId::new(orphan_group), BUDGET)
        .expect("the intermediate group leader should exit");
    assert!(
        process_is_active(ProcessId::new(orphan), Instant::now() + BUDGET)
            .expect("the orphan should be observable"),
        "the orphaned writer should still be running before teardown",
    );

    let report = supervisor
        .terminate(child.as_mut(), BUDGET)
        .expect("session teardown should confirm the whole tree");

    assert!(
        report.survivors().is_empty(),
        "a confirmed teardown reports no survivors: {report}",
    );
    assert!(
        report.signalled_groups().contains(&orphan_group),
        "teardown signals the orphan's group even though its leader exited: {report}",
    );
    wait_until_inactive(ProcessId::new(orphan), BUDGET)
        .expect("the orphaned writer should be gone");
    wait_until_inactive(ProcessId::new(root), BUDGET).expect("the supervisor should be gone");
    guard.disarm();
}

/// The raw state character of the thread-group leader.
#[cfg(target_os = "linux")]
fn raw_leader_state(process_id: u32) -> std::io::Result<char> {
    let proc_directory =
        cap_std::fs_utf8::Dir::open_ambient_dir("/proc", cap_std::ambient_authority())?;
    let stat = proc_directory.read_to_string(format!("{process_id}/stat"))?;
    let (state, ..) = super::super::super::proc_stat_fields(&stat)?;
    Ok(state)
}

/// The number of threads in the process's thread group.
#[cfg(target_os = "linux")]
fn thread_count(process_id: u32) -> std::io::Result<usize> {
    let proc_directory =
        cap_std::fs_utf8::Dir::open_ambient_dir("/proc", cap_std::ambient_authority())?;
    Ok(proc_directory
        .read_dir(format!("{process_id}/task"))?
        .count())
}

/// Wait until the leader is a zombie while another thread remains.
#[cfg(target_os = "linux")]
fn wait_for_zombie_leader(process_id: u32, limit: Duration) -> std::io::Result<()> {
    let deadline = Instant::now() + limit;
    loop {
        let state = raw_leader_state(process_id)?;
        let threads = thread_count(process_id)?;
        if state == 'Z' && threads > 1 {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("process {process_id} did not become a zombie leader with a live thread"),
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A zombie leader with a live thread is a live group for teardown.
#[cfg(target_os = "linux")]
#[test]
fn teardown_reaches_a_zombie_leader_with_a_live_thread() {
    let (mut child, supervisor) =
        spawn_probe(ZOMBIE_LEADER_PROBE, configure).expect("the zombie-leader probe should start");
    let worker = require_marked_pid(child.as_mut(), &supervisor, ZOMBIE_LEADER_MARKER);
    let mut guard = WriterGuard::new(worker);
    wait_for_zombie_leader(worker, ZOMBIE_STARTUP)
        .expect("the worker should become a zombie leader");

    let state = super::super::scan::process_state(ProcessId::new(worker), Instant::now() + BUDGET)
        .expect("the folded process state should be readable")
        .expect("the worker should still exist");
    assert!(
        state.is_running(),
        "the sleeping worker must keep the group running: {state:?}",
    );
    assert!(
        process_is_active(ProcessId::new(worker), Instant::now() + BUDGET)
            .expect("the worker should be observable"),
        "a zombie leader with a live thread must read as active",
    );

    let report = supervisor
        .terminate(child.as_mut(), BUDGET)
        .expect("teardown should confirm the tree");
    assert!(
        report.survivors().is_empty(),
        "a confirmed teardown reports no survivors: {report}",
    );
    wait_until_inactive(ProcessId::new(worker), BUDGET).expect("the python worker should be gone");
    guard.disarm();
}

/// Wait until `process_id` has exited without reaping it.
#[cfg(target_os = "linux")]
fn wait_for_exit_without_reaping(process_id: u32, limit: Duration) -> std::io::Result<()> {
    use nix::sys::wait::{Id, WaitPidFlag, WaitStatus};
    let raw = i32::try_from(process_id)
        .map_err(|_| std::io::Error::other("invalid process identifier"))?;
    let deadline = Instant::now() + limit;
    loop {
        let status = nix::sys::wait::waitid(
            Id::Pid(Pid::from_raw(raw)),
            WaitPidFlag::WEXITED | WaitPidFlag::WNOHANG | WaitPidFlag::WNOWAIT,
        )
        .map_err(std::io::Error::from)?;
        if !matches!(status, WaitStatus::StillAlive) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("process {process_id} did not exit before the bound"),
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A running root reports the freeze-confirmation timeout.
#[cfg(target_os = "linux")]
#[test]
fn a_running_root_reports_the_freeze_timeout() {
    let mut child = Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("the sleeping root should start");

    let error = super::super::exit::confirm_stopped(child.id(), Instant::now())
        .expect_err("a running root cannot confirm the stop");

    assert_eq!(
        error.kind(),
        std::io::ErrorKind::TimedOut,
        "an expired confirmation is a timeout: {error}",
    );
    let _kill = child.kill();
    let _wait = child.wait();
}

/// A root that exited before enumeration is reported as such.
#[cfg(target_os = "linux")]
#[test]
fn an_exited_root_is_reported_before_enumeration() {
    let mut child = Command::new("true")
        .spawn()
        .expect("the short-lived root should start");
    wait_for_exit_without_reaping(child.id(), BUDGET)
        .expect("the root should exit before the bound");

    let error = super::super::exit::confirm_stopped(child.id(), Instant::now() + BUDGET)
        .expect_err("an exited root cannot confirm the stop");

    assert!(
        error.to_string().contains("exited before"),
        "the error names the pre-enumeration exit: {error}",
    );
    let _status = child.wait();
}
