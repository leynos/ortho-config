//! Regressions for operation deadlines around child polling.

use super::super::{
    Operation, RunHooks, Timing, WaitProcess, cleanup_incomplete, deadline_exceeded, kill_child,
    poll_child, run_with_hooks, run_with_timing, spawn_owned, wait_for_exit,
};
use anyhow::{Context, Result, ensure};
use process_wrap::std::ChildWrapper;
use std::process::{ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn expired_cached_completion_times_out_without_polling() -> Result<()> {
    let (mut child, status) = completed_probe_child()?;
    let timeout = Duration::from_millis(100);
    let deadline = Instant::now()
        .checked_sub(Duration::from_millis(1))
        .context("construct expired deadline")?;
    let mut readers = Vec::new();
    let mut poll_called = false;
    let error = wait_for_exit(
        WaitProcess {
            child: child.as_mut(),
            readers: &mut readers,
            operation: "reject expired cached completion",
            deadline,
            timeout,
            status: Some(status),
        },
        |active_child| {
            poll_called = true;
            active_child.try_wait()
        },
    )
    .expect_err("cached completion after expiry should time out");
    let diagnostic = format!("{error:#}");

    ensure!(deadline_exceeded(&error), "deadline error lost its type");
    ensure!(!poll_called, "expired operation polled the child");
    ensure!(
        diagnostic.contains("subprocess completed after operation deadline"),
        "late-completion reason missing: {diagnostic}"
    );
    Ok(())
}

#[test]
fn completion_returned_after_poll_deadline_times_out() -> Result<()> {
    let (mut child, status) = completed_probe_child()?;
    let timeout = Duration::from_millis(100);
    let deadline = Instant::now()
        .checked_add(timeout)
        .context("construct operation deadline")?;
    let mut readers = Vec::new();
    let mut poll_returned_late = false;
    let error = wait_for_exit(
        WaitProcess {
            child: child.as_mut(),
            readers: &mut readers,
            operation: "reject late poll completion",
            deadline,
            timeout,
            status: None,
        },
        |_child| {
            while Instant::now() <= deadline {
                thread::sleep(Duration::from_millis(1));
            }
            poll_returned_late = true;
            Ok(Some(status))
        },
    )
    .expect_err("poll completion after expiry should time out");
    let diagnostic = format!("{error:#}");

    ensure!(deadline_exceeded(&error), "deadline error lost its type");
    ensure!(
        poll_returned_late,
        "injected poll did not cross the deadline"
    );
    ensure!(
        diagnostic.contains("subprocess completed after operation deadline"),
        "late-completion reason missing: {diagnostic}"
    );
    Ok(())
}

/// Polling stops at the work window, not the full operation budget.
///
/// The probe finishes inside the three-second budget but after the 1.5-second
/// work window, so a runner that polls to the full deadline would report
/// success instead of a timeout.
#[test]
fn polling_stops_at_the_work_deadline() -> Result<()> {
    let mut command = super::probe_command("probes::sleep_probe")?;
    let error = run_with_hooks(
        &mut command,
        Operation("stop polling at the work deadline"),
        super::execution_policy(Duration::from_secs(3), Duration::from_secs(3), 1024 * 1024),
        RunHooks {
            stdin: None,
            observer: |_: &[u8]| {},
            poll: poll_child,
            kill: kill_child,
        },
    )
    .expect_err("the probe sleeps past the work window but inside the full budget");
    let diagnostic = format!("{error:#}");

    ensure!(
        deadline_exceeded(&error),
        "work-window timeout lost its typed cause: {diagnostic}"
    );
    ensure!(
        diagnostic.contains("after 1500ms"),
        "timeout reported the full budget instead of the work window: {diagnostic}"
    );
    Ok(())
}

/// A poll that overruns the whole budget leaves cleanup no time, so the
/// readers must have ended at the operation deadline rather than after it.
///
/// The probe keeps both output pipes open for two seconds. A reader that only
/// noticed cancellation after the deadline would still be parked when cleanup
/// arrives with no window left; it would then be detached and reported as
/// unfinished instead of cancelled. The diagnostic distinguishes the two.
#[test]
fn readers_end_at_the_operation_deadline_when_cleanup_has_no_time_left() -> Result<()> {
    let mut command = super::probe_command("probes::sleep_probe")?;
    let started = Instant::now();
    let error = run_with_timing(
        &mut command,
        Operation("bound readers at the original operation deadline"),
        Timing {
            policy: super::execution_policy(
                Duration::from_millis(400),
                Duration::from_secs(5),
                1024 * 1024,
            ),
            deadline_origin: std::convert::identity,
        },
        RunHooks {
            stdin: None,
            observer: |_: &[u8]| {},
            poll: |child: &mut dyn ChildWrapper| {
                // A blocking wait that outlives the entire operation budget.
                thread::sleep(Duration::from_millis(800));
                child.try_wait()
            },
            kill: kill_child,
        },
    )
    .expect_err("a poll that overruns the whole budget must fail as a deadline");
    let elapsed = started.elapsed();
    let diagnostic = format!("{error:#}");

    ensure!(
        deadline_exceeded(&error),
        "overrun lost its typed timeout cause: {diagnostic}"
    );
    ensure!(
        cleanup_incomplete(&error),
        "an exhausted cleanup window cannot confirm the tree: {diagnostic}"
    );
    ensure!(
        elapsed < Duration::from_millis(1600),
        "runner waited beyond the exhausted cleanup window: {elapsed:?}"
    );
    ensure!(
        diagnostic.contains("owned process tree did not complete before the cleanup deadline"),
        "unconfirmed tree evidence missing: {diagnostic}"
    );
    ensure!(
        diagnostic.contains("stdout reader was cancelled before EOF"),
        "stdout reader did not end by the operation deadline: {diagnostic}"
    );
    ensure!(
        diagnostic.contains("stderr reader was cancelled before EOF"),
        "stderr reader did not end by the operation deadline: {diagnostic}"
    );
    Ok(())
}

fn completed_probe_child() -> Result<(Box<dyn ChildWrapper>, ExitStatus)> {
    let mut command = super::probe_command("probes::bounded_success_output_probe")?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = spawn_owned(command)?;
    let timeout = Duration::from_secs(5);
    let started = Instant::now();
    let deadline = started
        .checked_add(timeout)
        .context("construct completed-probe deadline")?;
    let mut readers = Vec::new();
    let status = wait_for_exit(
        WaitProcess {
            child: child.as_mut(),
            readers: &mut readers,
            operation: "complete owned deadline probe",
            deadline,
            timeout,
            status: None,
        },
        process_wrap::std::ChildWrapper::try_wait,
    )?;
    ensure!(
        status.success(),
        "controlled completion probe failed: {status}"
    );
    Ok((child, status))
}
