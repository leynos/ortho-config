//! Binding the spawned root to its Job Object before any wrapper hook runs.
//!
//! The spawner closure runs after every `pre_spawn` hook and before any
//! `post_spawn` or `wrap_child` hook. It reapplies the effective creation
//! flags, starts the child, assigns the raw child to the job and records the
//! retained root handle. If a later hook fails the spawn, the bound root is
//! terminated and its exit confirmed before the error is returned.

use super::super::owner::{JobObjectOwner, bind_spawned_root};
use super::super::{active_processes, lock_job_state, terminate_job};
use super::{Supervisor, observe_root_exit, sleep_until};
use process_wrap::std::{ChildWrapper, CommandWrap, CreationFlags};
use std::io;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::{CREATE_SUSPENDED, PROCESS_CREATION_FLAGS};

/// Bound on confirming that a failed spawn's bound root has exited.
const FAILED_SPAWN_CLEANUP_BOUND: Duration = Duration::from_secs(2);

/// Creation flags with no caller bits set.
const NO_CREATION_FLAGS: PROCESS_CREATION_FLAGS = PROCESS_CREATION_FLAGS(0);

/// Spawn `command` through the configured Job Object spawner.
///
/// The command must share its job, root and creation-flag slots with
/// `supervisor`, which `configure` and `configure_session` arrange. Caller
/// [`CreationFlags`] are read while the wrapper map is intact, combined with
/// `CREATE_SUSPENDED`, and applied by the spawner after every `pre_spawn`
/// hook, so a later wrapper cannot clear suspension. The raw child is bound to
/// the job before any `post_spawn` or `wrap_child` hook can observe it. If a
/// hook fails after binding, the bound root is terminated and its exit
/// confirmed before the error is returned.
///
/// # Errors
///
/// Returns an error when the command is not configured with `supervisor`,
/// the spawn or a wrapper hook fails, or terminating the bound root after a
/// failed spawn cannot be confirmed.
pub(in crate::tree) fn spawn_command(
    supervisor: &Supervisor,
    command: &mut CommandWrap,
) -> io::Result<Box<dyn ChildWrapper>> {
    let configured = command
        .get_wrap::<JobObjectOwner>()
        .is_some_and(|owner| owner.shares_state(supervisor));
    if !configured {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            concat!(
                "the command must be configured with this Supervisor; ",
                "call configure or configure_session on the command before spawning",
            ),
        ));
    }
    let flags = effective_creation_flags(command.get_wrap::<CreationFlags>());
    *lock_job_state(&supervisor.creation_flags) = Some(flags);
    let bound = AtomicBool::new(false);
    let result =
        command.spawn_with(|spawn_command| spawn_bound_root(supervisor, spawn_command, &bound));
    match result {
        Ok(child) => Ok(child),
        Err(error) => {
            if !bound.load(Ordering::Acquire) {
                return Err(error);
            }
            terminate_bound_root(supervisor).map_err(|cleanup_error| {
                io::Error::new(
                    error.kind(),
                    format!(
                        "{error}; terminating the bound root after the failed spawn also failed: {cleanup_error}"
                    ),
                )
            })?;
            Err(error)
        }
    }
}

/// Combine `CREATE_SUSPENDED` with any caller `CreationFlags` wrapper.
///
/// `CreationFlags` is the only way a caller can express creation flags to
/// `process-wrap` without being overwritten; `Command::creation_flags` has no
/// getter, so a wrapper that sets flags directly is superseded by the
/// spawner's reapplication.
fn effective_creation_flags(caller: Option<&CreationFlags>) -> u32 {
    let caller_flags = caller.map_or(NO_CREATION_FLAGS, |flags| flags.0);
    let combined: PROCESS_CREATION_FLAGS = caller_flags | CREATE_SUSPENDED;
    combined.0
}

/// Apply the prepared flags, spawn the root, and bind it to the job.
///
/// `bound` is set only after the root has been assigned, resumed and recorded,
/// so a failure before binding is not mistaken for a bound root that needs
/// termination.
fn spawn_bound_root(
    supervisor: &Supervisor,
    command: &mut Command,
    bound: &AtomicBool,
) -> io::Result<Child> {
    let flags = (*lock_job_state(&supervisor.creation_flags)).ok_or_else(|| {
        io::Error::other("process-tree creation flags were not prepared before spawn")
    })?;
    command.creation_flags(flags);
    let mut child = command.spawn()?;
    bind_spawned_root(&supervisor.job, &supervisor.root, &mut child)?;
    bound.store(true, Ordering::Release);
    Ok(child)
}

/// Terminate a root bound by a failed spawn and confirm that it exits.
///
/// The raw `Child` returned by the spawner is dropped without being killed
/// when a later hook fails, so the job is terminated here and the retained
/// root handle and aggregated active count must both confirm the root exited.
fn terminate_bound_root(supervisor: &Supervisor) -> io::Result<()> {
    let job = supervisor.job_handle()?;
    let root = supervisor.root_handle()?;
    terminate_job(&job)?;
    let deadline = Instant::now() + FAILED_SPAWN_CLEANUP_BOUND;
    loop {
        let root_exited = observe_root_exit(&root)?;
        let active = active_processes(&job)?;
        if root_exited && active == 0 {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "the bound root did not exit after its job was terminated (root exited={root_exited}, active processes={active})"
                ),
            ));
        }
        sleep_until(deadline);
    }
}

#[cfg(test)]
mod tests {
    //! Pure checks for the creation-flag combination.

    use super::effective_creation_flags;
    use process_wrap::std::CreationFlags;
    use windows::Win32::System::Threading::{CREATE_NO_WINDOW, CREATE_SUSPENDED};

    #[test]
    fn suspension_is_always_combined_with_caller_flags() {
        assert_eq!(
            effective_creation_flags(None),
            CREATE_SUSPENDED.0,
            "a command without a CreationFlags wrapper must still request suspension",
        );
        let caller = CreationFlags(CREATE_NO_WINDOW);
        assert_eq!(
            effective_creation_flags(Some(&caller)),
            CREATE_NO_WINDOW.0 | CREATE_SUSPENDED.0,
            "caller creation flags must be preserved alongside suspension",
        );
    }
}
