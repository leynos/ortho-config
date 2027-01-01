//! Regressions for operation deadline origin and cleanup reservation.

use super::super::{
    Operation, RunHooks, Timing, deadline_exceeded, kill_child, no_before_spawn, poll_child,
    run_with_timing,
};
use super::{execution_policy, probe_command};
use anyhow::{Result, ensure};
use std::time::{Duration, Instant};

/// The work window counts from the deadline origin, so a delayed origin grants
/// the full work allowance after it rather than expiring early.
#[test]
fn work_window_shares_the_deadline_origin() -> Result<()> {
    let delay = Duration::from_millis(300);
    // A 1-second budget reserves 200 ms for cleanup, leaving an 800 ms work
    // window that should begin after the injected origin delay.
    let policy = execution_policy(Duration::from_secs(1), Duration::from_millis(200), 1024);
    let mut command = probe_command("probes::sleep_probe")?;
    let started = Instant::now();
    let timing = Timing {
        policy,
        deadline_origin: move |origin: Instant| origin + delay,
    };
    let error = run_with_timing(
        &mut command,
        Operation("measure work window from deadline origin"),
        timing,
        RunHooks {
            stdin: None,
            observer: |_: &[u8]| {},
            poll: poll_child,
            kill: kill_child,
            before_spawn: no_before_spawn,
        },
    )
    .expect_err("the sleeping probe should exceed the work window");
    let elapsed = started.elapsed();

    ensure!(
        deadline_exceeded(&error),
        "origin-delayed probe lost its typed timeout cause"
    );
    ensure!(
        elapsed >= delay + policy.work_timeout(),
        "work window ignored the deadline origin: {elapsed:?} elapsed, expected at least {:?}",
        delay + policy.work_timeout()
    );
    Ok(())
}
