//! Behaviour of the probe waits, using only fake children (no Cargo, no build).

use super::{ProbeBudget, ProbeProcess};
use anyhow::{Result, ensure};
use std::process::Command;
use std::time::{Duration, Instant};

/// A child that exits with status 3 at once.
fn exits_early() -> Command {
    #[cfg(unix)]
    {
        let mut command = Command::new("sh");
        command.args(["-c", "exit 3"]);
        command
    }
    #[cfg(windows)]
    {
        let mut command = Command::new("cmd");
        command.args(["/C", "exit 3"]);
        command
    }
}

/// A child that stays alive far longer than any test budget here.
fn stays_alive() -> Command {
    #[cfg(unix)]
    {
        let mut command = Command::new("sleep");
        command.arg("60");
        command
    }
    #[cfg(windows)]
    {
        let mut command = Command::new("ping");
        command.args(["-n", "60", "127.0.0.1"]);
        command
    }
}

#[test]
fn a_probe_that_exits_before_ready_is_named_with_its_status() -> Result<()> {
    let mut probe = ProbeProcess::spawn(&mut exits_early())?;
    let budget = ProbeBudget::of(Duration::from_secs(30));
    let error = probe
        .wait_until(&budget, "publishing the file", || Ok(false))
        .err()
        .ok_or_else(|| anyhow::anyhow!("the wait succeeded for a probe that never published"))?;
    let message = format!("{error:#}");
    ensure!(
        message.contains("exited with") && message.contains("publishing the file"),
        "the early exit should name the status and the wait: {message}"
    );
    Ok(())
}

#[test]
fn a_stuck_probe_is_killed_and_the_wait_named_when_the_budget_runs_out() -> Result<()> {
    let mut probe = ProbeProcess::spawn(&mut stays_alive())?;
    let budget = ProbeBudget::of(Duration::from_millis(200));
    let started = Instant::now();
    let error = probe
        .wait_until(&budget, "publishing the file", || Ok(false))
        .err()
        .ok_or_else(|| anyhow::anyhow!("the wait succeeded for a probe that never published"))?;
    let message = format!("{error:#}");
    ensure!(
        message.contains("publishing the file") && message.contains("budget ran out"),
        "the stall should name the wait and the budget: {message}"
    );
    ensure!(
        started.elapsed() < Duration::from_secs(20),
        "the stuck probe should stop at the budget, not the sleep"
    );
    let child = probe
        .0
        .as_mut()
        .ok_or_else(|| anyhow::anyhow!("the probe handle should still be held"))?;
    ensure!(
        child.try_wait()?.is_some(),
        "timeout cleanup should have killed and reaped the stuck probe"
    );
    Ok(())
}

#[test]
fn waits_in_one_test_share_a_single_budget() -> Result<()> {
    let budget = ProbeBudget::of(Duration::from_secs(2));
    let mut first = ProbeProcess::spawn(&mut stays_alive())?;
    let first_result = first.wait_until(&budget, "the first file", || Ok(false));
    ensure!(
        first_result.is_err(),
        "the first wait should exhaust the budget"
    );
    let second = ProbeProcess::spawn(&mut stays_alive())?;
    let second_started = Instant::now();
    let second_result = second.wait(&budget);
    ensure!(
        second_result.is_err(),
        "the second wait inherits the spent budget"
    );
    // A fresh 2 s budget would hold the second wait for about 2 s; the spent
    // one ends it at once, with a wide margin for a loaded host.
    ensure!(
        second_started.elapsed() < Duration::from_secs(1),
        "the second wait must not start a fresh budget: {:?}",
        second_started.elapsed()
    );
    Ok(())
}

#[test]
fn a_probe_that_publishes_is_ready_without_exiting() -> Result<()> {
    let mut probe = ProbeProcess::spawn(&mut stays_alive())?;
    let budget = ProbeBudget::of(Duration::from_secs(30));
    probe.wait_until(&budget, "publishing the file", || Ok(true))
}
