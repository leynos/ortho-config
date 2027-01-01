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
        let child = process_runner::finish_wrapped_spawn(&mut wrapped, guard, &tree)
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
