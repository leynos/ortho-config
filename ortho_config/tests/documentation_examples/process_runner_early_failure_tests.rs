//! Early-failure cleanup regressions for reader end-of-file handling.
//!
//! Cleanup reserves part of a short window before asking readers to stop, so
//! readers that can still reach end-of-file are joined instead of cancelled.
//! A failing root that exits before the deadline while a descendant holds its
//! pipes is a normal completion with a non-zero status; the failure path is
//! reached by a wait error before the operation deadline, and it must still
//! terminate the tree and let both readers observe end-of-file.

use super::super::{
    Operation, RunHooks, cleanup_incomplete, kill_child, no_before_spawn, poll_child,
    run_with_hooks,
};
use super::probes::EARLY_FAILURE_READY_MARKER;
use super::{execution_policy, probe_command};
use anyhow::{Result, anyhow, ensure};
use process_wrap::std::ChildWrapper;
use std::io;
use std::time::{Duration, Instant};

/// Run the sleeping probe with a wait hook that fails before any deadline.
fn run_early_wait_failure(cleanup_timeout: Duration) -> Result<anyhow::Error> {
    let mut command = probe_command("probes::sleep_probe")?;
    let mut fail_first_poll = true;
    let outcome = run_with_hooks(
        &mut command,
        Operation("clean up after an early wait failure"),
        execution_policy(Duration::from_secs(1), cleanup_timeout, 1024 * 1024),
        RunHooks {
            stdin: None,
            observer: |_: &[u8]| {},
            poll: move |child: &mut dyn ChildWrapper| {
                if fail_first_poll {
                    fail_first_poll = false;
                    Err(io::Error::other("injected early wait failure"))
                } else {
                    child.try_wait()
                }
            },
            kill: kill_child,
            before_spawn: no_before_spawn,
        },
    );
    match outcome {
        Ok(_) => Err(anyhow!(
            "an injected early wait failure must surface as an error"
        )),
        Err(error) => Ok(error),
    }
}

/// Check the primary error survived and both readers observed end-of-file.
fn assert_readers_reached_eof(error: &anyhow::Error, started: Instant) -> Result<()> {
    let diagnostic = format!("{error:#}");
    ensure!(
        error.root_cause().to_string() == "injected early wait failure",
        "primary wait error changed: {}",
        error.root_cause()
    );
    ensure!(
        !diagnostic.contains("reader was cancelled before EOF")
            && !diagnostic.contains("reader did not finish before the cleanup deadline"),
        "readers were cancelled instead of observing end-of-file: {diagnostic}"
    );
    ensure!(
        started.elapsed() < Duration::from_secs(1),
        "cleanup outlived its bounded window: {:?}",
        started.elapsed()
    );
    Ok(())
}

/// An early wait failure with a generous cleanup window reaches end-of-file.
///
/// The poll hook fails immediately while the sleeping probe holds both pipes
/// open. Cleanup kills the owned tree and waits for both readers to observe
/// end-of-file, so it completes without cancelling a reader or masking the
/// primary wait error.
#[test]
fn early_failure_cleanup_lets_readers_reach_eof() -> Result<()> {
    let started = Instant::now();
    let error = run_early_wait_failure(Duration::from_millis(700))?;
    assert_readers_reached_eof(&error, started)?;
    let diagnostic = format!("{error:#}");
    ensure!(
        !cleanup_incomplete(&error),
        "cleanup was marked incomplete: {diagnostic}"
    );
    Ok(())
}

/// A short cleanup window splits its remaining time before cancelling readers.
///
/// With 50 ms of cleanup the split leaves about 25 ms for the readers to
/// observe end-of-file after the tree is killed; the previous fixed 50 ms
/// lead left no window at all and cancelled them at once. The tree-completion
/// scan itself may spend the whole short window on a busy host, so this case
/// asserts the reader evidence only. Windows is excluded because its
/// thread-park timer rounds to roughly 15.6 ms, so a 25 ms window is not a
/// reliable discriminator there; the arithmetic property covers the split on
/// every platform.
#[cfg(unix)]
#[test]
fn short_cleanup_window_split_lets_readers_reach_eof() -> Result<()> {
    let started = Instant::now();
    let error = run_early_wait_failure(Duration::from_millis(50))?;
    assert_readers_reached_eof(&error, started)
}

/// A failing root that leaves a pipe-holding descendant completes normally.
///
/// The runner reports a non-zero exit status as a completed operation rather
/// than a wait failure. Tree termination kills the descendant that inherited
/// the pipes, both readers observe end-of-file, and the captured readiness
/// marker proves stdout was drained before the root failed.
#[test]
fn failing_root_with_pipe_holding_descendant_completes_cleanup() -> Result<()> {
    let mut command = probe_command("probes::early_failure_pipe_probe")?;
    let started = Instant::now();
    let output = run_with_hooks(
        &mut command,
        Operation("complete after a failing root leaves a pipe holder"),
        execution_policy(Duration::from_secs(5), Duration::from_secs(1), 1024 * 1024),
        RunHooks {
            stdin: None,
            observer: |_: &[u8]| {},
            poll: poll_child,
            kill: kill_child,
            before_spawn: no_before_spawn,
        },
    )?;

    ensure!(
        output.status.code() == Some(1),
        "failing root status changed: {}",
        output.status
    );
    ensure!(
        output
            .stdout
            .windows(EARLY_FAILURE_READY_MARKER.len())
            .any(|window| window == EARLY_FAILURE_READY_MARKER),
        "readiness marker was not captured: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    ensure!(
        started.elapsed() < Duration::from_secs(2),
        "cleanup waited for the pipe holder to exit naturally: {:?}",
        started.elapsed()
    );
    Ok(())
}
