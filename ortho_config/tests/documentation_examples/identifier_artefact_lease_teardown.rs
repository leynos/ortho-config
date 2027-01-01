//! Supervisor-tree teardown and exit waiting for the lease helper.
//!
//! [`Helper`] owns the second test process and its supervised tree. This
//! module carries the teardown state machine: waiting for the root to exit,
//! running a confirmed supervisor-tree teardown when a bound expires, and
//! leaking the handles from a failed drop-time backstop so the inherited lease
//! stays held. Keeping these side-effecting operations apart from the helper's
//! spawn and wait policy lets each module state its own contract.

use super::{Helper, POLL_INTERVAL, TEARDOWN};
use crate::process_runner;
use anyhow::{Context, Result, anyhow, ensure};
use std::fmt;
use std::process::ExitStatus;
use std::time::{Duration, Instant};
use test_helpers::process::TreeTermination;

/// The handles that own the helper and its supervised tree.
pub(crate) struct HelperHandles {
    /// Parent duplicate retained on unconfirmed teardown.
    pub(crate) transferred: Option<crate::identifier_artefact_e2e_support::TargetLease>,
    /// The helper and the platform tree wrapper that owns its group or job.
    pub(crate) child: Box<dyn process_wrap::std::ChildWrapper>,
    /// The handle that terminates the helper's whole supervised tree.
    pub(crate) tree: test_helpers::process::Supervisor,
}

/// How far the helper's supervisor-tree teardown has progressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TeardownState {
    /// No teardown has run yet.
    NotAttempted,
    /// Teardown confirmed that the whole tree was empty.
    Confirmed,
    /// The most recent teardown could not confirm completion.
    Failed,
}

impl Helper {
    /// Reap the child if it has exited, remembering the result.
    ///
    /// This writes: it polls the child with `try_wait()`, which reaps an
    /// exited root and caches its status. The name states that side effect so
    /// callers using it as a readiness check know it observes an exited child
    /// rather than merely reading a cache. Once supervisor-tree teardown has
    /// run there is no status left to cache, so this reports the cached value
    /// rather than asking the wrapper to reap an identifier that is no longer
    /// its child.
    pub(crate) fn reap_child_status(&mut self) -> Result<Option<ExitStatus>> {
        self.reap_child_status_before(None)
    }

    /// Reap the child while keeping any writer scan inside `deadline`.
    fn reap_child_status_until(&mut self, deadline: Instant) -> Result<Option<ExitStatus>> {
        self.reap_child_status_before(Some(deadline))
    }

    /// Reap the child, optionally bounding its writer scan by `deadline`.
    fn reap_child_status_before(
        &mut self,
        deadline: Option<Instant>,
    ) -> Result<Option<ExitStatus>> {
        if self.teardown != TeardownState::NotAttempted || self.status.is_some() {
            return Ok(self.status);
        }
        let handles = self.handles_mut()?;
        if let Some(scan_deadline) = deadline {
            test_helpers::process::tree::set_writer_scan_deadline(
                handles.child.as_mut(),
                scan_deadline,
            );
        }
        let status = handles.child.try_wait()?;
        self.status = status;
        Ok(status)
    }

    /// Wait for the child, reaping it when it exits, under a bounded wait.
    ///
    /// Each poll reaps the child through [`reap_child_status`](Self::reap_child_status)
    /// and caches its exit status; an expired wait returns a [`WaitTimeout`]
    /// error and sends no signal. Use
    /// [`expire_and_teardown`](Self::expire_and_teardown) when the caller must
    /// tear the tree down after the bound.
    ///
    /// # Errors
    ///
    /// Returns the wrapper's error when reaping fails, or a [`WaitTimeout`]
    /// when the child has not exited by `limit`.
    pub(crate) fn wait_for_exit(&mut self, limit: Duration) -> Result<ExitStatus> {
        let deadline = Instant::now() + limit;
        loop {
            if let Some(status) = self.reap_child_status_until(deadline)? {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                return Err(anyhow::Error::new(WaitTimeout { limit }));
            }
            std::thread::sleep(POLL_INTERVAL);
        }
    }

    /// Wait for the child, tearing the whole tree down on expiry.
    ///
    /// A confirmed teardown is carried as [`ConfirmedTeardown`], so a caller
    /// can assert that the target was released only after the tree stopped. A
    /// teardown that could not confirm completion keeps its evidence and is
    /// marked through the runner's cleanup-incomplete convention.
    pub(crate) fn expire_and_teardown(&mut self, limit: Duration) -> Result<ExitStatus> {
        if let Some(report) = self.confirmed_teardown.as_ref() {
            // `TreeTermination` is `Copy` on Windows and owns its group lists
            // on Unix, so each platform takes the stored report its own way.
            #[cfg(windows)]
            let stored = *report;
            #[cfg(not(windows))]
            let stored = TreeTermination::clone(report);
            return Err(
                anyhow!("the second test process tree was already torn down")
                    .context(ConfirmedTeardown(stored)),
            );
        }
        match self.wait_for_exit(limit) {
            Ok(status) => Ok(status),
            Err(error) if is_wait_timeout(&error) => {
                let timeout = anyhow!("the second test process did not exit within {limit:?}");
                match self.terminate_tree() {
                    Ok(report) => Err(timeout.context(ConfirmedTeardown(report))),
                    Err(teardown) => Err(process_runner::incomplete_cleanup(timeout.context(
                        format!("supervisor-tree teardown was not confirmed: {teardown:#}"),
                    ))),
                }
            }
            Err(error) => Err(error),
        }
    }

    /// Terminate the helper's whole supervised tree and report the confirmation.
    ///
    /// A confirmed teardown is not repeated. A failed one stays retryable so
    /// [`Drop`] can make one recovery attempt while the platform still holds
    /// the lease. The root must still be unreaped, which is the state
    /// [`expire_and_teardown`](Self::expire_and_teardown) is in when its bound
    /// expires.
    ///
    /// # Errors
    ///
    /// Returns an error when the handles were already released, teardown was
    /// already confirmed, or the supervisor could not confirm the tree empty.
    pub(crate) fn terminate_tree(&mut self) -> Result<TreeTermination> {
        ensure!(
            self.teardown != TeardownState::Confirmed,
            "supervisor-tree teardown was already confirmed for the second test process",
        );
        self.teardown_attempts = self.teardown_attempts.saturating_add(1);
        let handles = self.handles_mut()?;
        let outcome = handles
            .tree
            .terminate(handles.child.as_mut(), TEARDOWN)
            .context("terminate the second test process tree");
        match outcome {
            Ok(report) => {
                self.teardown = TeardownState::Confirmed;
                // `TreeTermination` is `Copy` on Windows and owns its group lists on
                // Unix, so each platform stores the report its own way.
                #[cfg(windows)]
                let stored = report;
                #[cfg(not(windows))]
                let stored = report.clone();
                self.confirmed_teardown = Some(stored);
                Ok(report)
            }
            Err(error) => {
                self.teardown = TeardownState::Failed;
                Err(error)
            }
        }
    }

    /// Kill the helper without waiting for the tree it may have started.
    ///
    /// On Unix the helper leads its own process group, so this reaches the
    /// helper alone; its nested build survives. On Windows the shared wrapper's
    /// Job Object owns the hierarchy, so terminating the job reaches the
    /// nested build too.
    ///
    /// # Errors
    ///
    /// Returns an error when the root already exited, the kill request fails,
    /// or the child is not reaped within [`TEARDOWN`].
    pub(crate) fn kill_alone(&mut self) -> Result<()> {
        ensure!(
            self.status.is_none(),
            "the second test process had already exited before it was killed",
        );
        self.handles_mut()?
            .child
            .start_kill()
            .context("kill the second test process")?;
        let _status = self.wait_for_exit(TEARDOWN)?;
        // On Windows the shared Job Object terminates every process beneath
        // the root, so a completed wait has already drained the whole tree.
        #[cfg(windows)]
        {
            self.tree_drained = true;
        }
        Ok(())
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        // A successful helper has finished its own supervised work. An
        // unsuccessful one may have exited while its nested tree was still
        // unconfirmed, so it still needs the backstop teardown (which reports
        // that the reaped root cannot be confirmed).
        if self.handles.is_none() {
            return;
        }
        if self.is_finished() {
            return;
        }
        let root = self.handles.as_ref().map(|handles| handles.child.id());
        if let Err(error) = self.terminate_tree() {
            report_teardown_failure(root, &error);
            // Drop has no caller to receive an explicit retained value, so the
            // handles are leaked deliberately: dropping them would close the
            // inherited lease while an unconfirmed descendant may still write.
            self.leak_handles();
        }
    }
}

/// A timeout error that also carries a confirmed supervisor-tree teardown.
#[derive(Debug)]
pub(crate) struct ConfirmedTeardown(pub(crate) TreeTermination);

impl fmt::Display for ConfirmedTeardown {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "supervisor-tree teardown confirmed: {}", self.0)
    }
}

impl std::error::Error for ConfirmedTeardown {}

/// The second process did not exit within its wait bound.
#[derive(Debug)]
pub(crate) struct WaitTimeout {
    /// The bound that expired.
    limit: Duration,
}

impl fmt::Display for WaitTimeout {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "the second test process did not exit within {:?}",
            self.limit,
        )
    }
}

impl std::error::Error for WaitTimeout {}

/// Whether `error` is an expired wait rather than another failure.
pub(crate) fn is_wait_timeout(error: &anyhow::Error) -> bool {
    error
        .chain()
        .any(|cause| cause.downcast_ref::<WaitTimeout>().is_some())
}

/// Say on standard error why a drop-time teardown could not be confirmed.
///
/// A failure during drop has no caller left to return to, and the target lease
/// still protects the build. Reporting it keeps the leftover visible instead of
/// silently claiming a clean teardown.
#[expect(
    clippy::print_stderr,
    reason = "a failure during drop has no caller left to report it to"
)]
fn report_teardown_failure(root: Option<u32>, error: &anyhow::Error) {
    let category = error
        .chain()
        .find_map(|cause| cause.downcast_ref::<std::io::Error>())
        .map_or_else(
            || "unconfirmed teardown".to_owned(),
            |io| format!("{:?}", io.kind()),
        );
    eprintln!("failed to terminate the second test process tree (root {root:?}): {category}");
}
