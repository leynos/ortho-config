//! Bound child-process ownership in cross-process bridge-build tests.

use anyhow::{Context, Result, ensure};
use std::process::{Child, Command};
use std::thread;
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(10);

/// One backstop shared by every wait in a test.
///
/// It is not a performance bound: a healthy probe on a loaded host is still
/// compiling or queueing well inside it. It exists so a hung probe is named,
/// killed and reaped, with the wait that stalled, before the runner's 600 s
/// default test allowance ends the test without saying why. One budget covers
/// all the sequential waits of a test, so they cannot stack past it.
#[derive(Clone, Copy, Debug)]
pub(in crate::bridge::bridge_build::tests) struct ProbeBudget {
    deadline: Instant,
    total: Duration,
}

impl ProbeBudget {
    /// The backstop for a whole test: 240 s, leaving 360 s of the 600 s
    /// default allowance for cleanup and reporting.
    pub(in crate::bridge::bridge_build::tests) fn standard() -> Self {
        Self::of(Duration::from_secs(240))
    }

    /// A budget of `total`, counted from now.
    pub(in crate::bridge::bridge_build::tests) fn of(total: Duration) -> Self {
        Self {
            deadline: Instant::now() + total,
            total,
        }
    }

    fn expired(&self) -> bool {
        Instant::now() >= self.deadline
    }
}

pub(in crate::bridge::bridge_build::tests) struct ProbeProcess(Option<Child>);

impl ProbeProcess {
    pub(in crate::bridge::bridge_build::tests) fn spawn(command: &mut Command) -> Result<Self> {
        Ok(Self(Some(command.spawn()?)))
    }

    /// Wait until `ready` reports true, failing at once if the probe exits first.
    ///
    /// Readiness is the probe publishing what the caller waits for, so a slow
    /// start under load is not a failure, while a probe that dies before it is
    /// ready is reported with its exit status. `budget` only names and stops a
    /// probe that hangs.
    pub(in crate::bridge::bridge_build::tests) fn wait_until(
        &mut self,
        budget: &ProbeBudget,
        what: &str,
        mut ready: impl FnMut() -> Result<bool>,
    ) -> Result<()> {
        let child = self
            .0
            .as_mut()
            .context("controlled probe process was already reaped")?;
        loop {
            if ready()? {
                return Ok(());
            }
            if let Some(status) = child
                .try_wait()
                .context("polling controlled owner process")?
            {
                // It may have published and exited between the two checks.
                ensure!(ready()?, "probe process exited with {status} before {what}");
                return Ok(());
            }
            if budget.expired() {
                stop_hung_probe(child);
                anyhow::bail!(
                    "probe process was still running, without {what}, when the test's {:?} probe budget ran out",
                    budget.total
                );
            }
            thread::sleep(POLL_INTERVAL);
        }
    }

    pub(in crate::bridge::bridge_build::tests) fn wait(
        mut self,
        budget: &ProbeBudget,
    ) -> Result<()> {
        let mut child = self
            .0
            .take()
            .context("controlled probe process was already reaped")?;
        wait_for_success(&mut child, budget)
    }
}

impl Drop for ProbeProcess {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut() {
            kill_probe(child);
            reap_after_kill(child);
        }
    }
}

/// Wait for the probe to exit, however long a loaded host takes to schedule it.
///
/// Only the shared budget bounds the wait: a cap short enough to be a useful
/// test bound is shorter than a probe's start-up under compile-admission load,
/// and failed sound code. A probe that dies is reported at once by its exit
/// status; one that hangs is named, killed and reaped when the budget runs out.
fn wait_for_success(child: &mut Child, budget: &ProbeBudget) -> Result<()> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                ensure!(status.success(), "probe process exited with {status}");
                return Ok(());
            }
            Ok(None) if !budget.expired() => thread::sleep(POLL_INTERVAL),
            Ok(None) => {
                stop_hung_probe(child);
                anyhow::bail!(
                    "probe process had not exited when the test's {:?} probe budget ran out",
                    budget.total
                );
            }
            Err(error) => {
                stop_hung_probe(child);
                return Err(error).context("waiting for controlled owner process");
            }
        }
    }
}

/// Kill a probe that outlived its budget and reap it before reporting.
fn stop_hung_probe(child: &mut Child) {
    kill_probe(child);
    reap_after_kill(child);
}

fn reap_after_kill(child: &mut Child) {
    let deadline = Instant::now() + Duration::from_secs(1);
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => thread::sleep(POLL_INTERVAL),
            Err(error) => {
                report_reap_failure(&error);
                break;
            }
        }
    }
}

/// Report a probe whose exit status could not be collected.
///
/// Separate from `reap_after_kill` so the polling loop keeps at most its own
/// branches: a `tracing` event expands into a branch ladder that inflates a
/// complexity score measured after macro expansion.
fn report_reap_failure(error: &std::io::Error) {
    tracing::warn!(error = %error, "failed to reap controlled test probe");
}

fn kill_probe(child: &mut Child) {
    if let Err(error) = child.kill() {
        tracing::warn!(error = %error, "failed to terminate controlled test probe");
    }
}

#[cfg(test)]
#[path = "bridge_build_test_process_tests.rs"]
mod tests;
