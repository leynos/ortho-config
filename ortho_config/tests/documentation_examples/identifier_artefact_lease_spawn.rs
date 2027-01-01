//! Spawning the second test process under the shared tree wrapper.
//!
//! The spawn sequence installs the runner's spawn guard and session-isolating
//! tree owner in the runner's order, so a wrapper failure cannot leave a
//! spawned root unsupervised. It lives apart from the helper's teardown state
//! and diagnostics so each module has one reason to change.

use super::{
    FixtureCargo, Helper, HelperHandles, INHERITED_LEASE_VARIABLE, TeardownState,
    child_test_command, process_runner,
};
use anyhow::{Context, Result};
use process_wrap::std::CommandWrap;
use std::path::Path;
use std::process::{Command, Stdio};
use test_helpers::process::spawn_guard::SpawnGuard;
use test_helpers::process::tree;

impl Helper {
    /// Start `test_name` from this binary as the root of a tree this test can
    /// kill.
    ///
    /// `test_name` is the child test's name, qualified by its module path, as
    /// `--exact` requires.
    pub(crate) fn spawn_for(test_name: &str, scratch: &Path) -> Result<Self> {
        Self::spawn_for_with_stdin(test_name, scratch, None)
    }

    /// Start `test_name`, optionally handing it an inherited handle on stdin.
    ///
    /// The lease-inheritance regression passes a duplicate of the target lease
    /// this way: the child keeps the lease held after this process drops its own
    /// handle, which is exactly the ordering an interrupted nested build needs.
    pub(crate) fn spawn_for_with_stdin(
        test_name: &str,
        scratch: &Path,
        stdin: Option<Stdio>,
    ) -> Result<Self> {
        let mut command = child_test_command(test_name, scratch)?;
        if let Some(handle) = stdin {
            command.stdin(handle);
        }
        Self::spawn_command(command)
    }

    /// Start a helper that adopts a lease the parent already holds.
    ///
    /// The helper receives a duplicate of the parent's lease handle on stdin
    /// and passes the same handle to its nested Cargo. The parent keeps its
    /// own handle until teardown is confirmed.
    pub(crate) fn spawn_adopting(
        test_name: &str,
        scratch: &Path,
        cargo: &FixtureCargo,
    ) -> Result<Self> {
        let mut command = child_test_command(test_name, scratch)?;
        command.env(INHERITED_LEASE_VARIABLE, "1");
        command.stdin(cargo.inherited_lease()?);
        Self::spawn_command(command)
    }

    /// Start a helper whose root exit status is hidden from confirmation.
    ///
    /// The inverted root observation only denies confirmation after the
    /// teardown has terminated the tree, so the drop backstop stops the
    /// helper and its descendants exactly as it would otherwise; it just
    /// cannot confirm that the stopped tree is empty.
    #[cfg(windows)]
    pub(crate) fn spawn_for_with_inverted_stdin(
        test_name: &str,
        scratch: &Path,
        stdin: Stdio,
    ) -> Result<Self> {
        let mut command = child_test_command(test_name, scratch)?;
        command.stdin(stdin);
        let mut wrapped = CommandWrap::from(command);
        // Install the guard and the tree owner in the runner's order, so a
        // wrapper failure cannot leave a spawned root unsupervised.
        let guard = SpawnGuard::new();
        guard.install(&mut wrapped);
        wrapped.wrap(InvertedRootObservation);
        Self::finish_spawn(wrapped, &guard)
    }

    /// Wrap and spawn one prepared helper command.
    fn spawn_command(command: Command) -> Result<Self> {
        let mut wrapped = CommandWrap::from(command);
        // Install the guard and the tree owner in the runner's order, so a
        // wrapper failure cannot leave a spawned root unsupervised.
        let guard = SpawnGuard::new();
        guard.install(&mut wrapped);
        Self::finish_spawn(wrapped, &guard)
    }

    /// Add the session tree owner to a guarded command and spawn it.
    fn finish_spawn(mut wrapped: CommandWrap, guard: &SpawnGuard) -> Result<Self> {
        let tree = tree::configure_session(&mut wrapped);
        let child = process_runner::finish_wrapped_spawn(&mut wrapped, guard)
            .context("start the second test process")?;
        Ok(Self {
            handles: Some(HelperHandles {
                child,
                tree,
                transferred: None,
            }),
            status: None,
            teardown: TeardownState::NotAttempted,
            teardown_attempts: 0,
            confirmed_teardown: None,
            tree_drained: false,
            leaks: None,
        })
    }
}

/// Windows wrapper that hides the root's exit status from teardown confirmation.
///
/// It is installed after the spawn guard and before the tree owner, so its
/// `wrap_child` runs before the Job Object wrapper's and the job wrapper's
/// child is this wrapper. The job wrapper's confirmation reads `try_wait`
/// through this layer; hiding the status leaves the job unable to confirm an
/// empty tree after it terminates every member, which is the unconfirmed
/// failure the drop backstop must retain the lease for. The root itself is
/// still terminated by the job.
#[cfg(windows)]
#[derive(Debug, Clone, Copy)]
struct InvertedRootObservation;

#[cfg(windows)]
impl process_wrap::std::CommandWrapper for InvertedRootObservation {
    fn wrap_child(
        &mut self,
        inner: Box<dyn process_wrap::std::ChildWrapper>,
        _core: &CommandWrap,
    ) -> std::io::Result<Box<dyn process_wrap::std::ChildWrapper>> {
        Ok(Box::new(InvertedRootChild { inner }))
    }
}

#[cfg(windows)]
#[derive(Debug)]
struct InvertedRootChild {
    /// The wrapped child whose exit status this layer hides.
    inner: Box<dyn process_wrap::std::ChildWrapper>,
}

#[cfg(windows)]
impl process_wrap::std::ChildWrapper for InvertedRootChild {
    fn inner(&self) -> &dyn process_wrap::std::ChildWrapper {
        self.inner.as_ref()
    }

    fn inner_mut(&mut self) -> &mut dyn process_wrap::std::ChildWrapper {
        self.inner.as_mut()
    }

    fn into_inner(self: Box<Self>) -> Box<dyn process_wrap::std::ChildWrapper> {
        self.inner
    }

    fn process_handle(&self) -> Option<std::os::windows::io::BorrowedHandle<'_>> {
        self.inner.process_handle()
    }

    fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        // Reap the real child but never report the exit, so confirmation
        // cannot observe that the root has finished.
        let _ = self.inner.try_wait()?;
        Ok(None)
    }

    fn wait(&mut self) -> std::io::Result<std::process::ExitStatus> {
        self.inner.wait()
    }
}
