//! Failure-path regressions for supervisor-tree teardown.
//!
//! These cases force the survivor confirmation, the single-spawn rule, and the
//! recorded-root check. They live apart from the success-path regressions so
//! each module keeps one concern.

use super::{
    BUDGET, Command, CommandWrap, Instant, Pid, ProcessId, Signal, killpg, process_is_active,
    spawn_supervised, supervised_probe, wait_until_inactive, wait_until_stopped,
};
use crate::process::tree::configure;

#[test]
fn an_expired_budget_reports_the_nested_group_and_leaves_the_root_stopped() {
    let mut probe = supervised_probe();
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

#[test]
fn teardown_refuses_a_child_that_is_not_the_recorded_root() {
    let (mut child, supervisor) = spawn_supervised().expect("the supervised probe should start");
    let mut other = Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("the unrelated child should start");
    let error = supervisor
        .terminate(&mut other, BUDGET)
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
    let _kill = other.kill();
    let _status = other.wait();
    let report = supervisor
        .terminate(child.as_mut(), BUDGET)
        .expect("the recorded child should still be terminable");
    assert!(
        report.survivors().is_empty(),
        "the matching teardown is confirmed: {report}",
    );
}
