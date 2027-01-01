//! Binding the spawned root to its Job Object before any wrapper hook runs.
//!
//! The spawner closure runs after every `pre_spawn` hook and before any
//! `post_spawn` or `wrap_child` hook. The spawner first arms the command's
//! owner so `pre_spawn` refuses a direct `CommandWrap::spawn` before a job or
//! child exists. It then verifies that the owner created the job in this
//! supervisor's slot, reapplies `CREATE_SUSPENDED`, starts the child, assigns
//! the raw child to the job and records the retained root handle. If a later
//! hook fails the spawn, the bound root is terminated and its exit confirmed
//! before the error is returned.

use super::super::owner::bind_spawned_root;
use super::super::{active_processes, terminate_job};
use super::{Supervisor, lock, observe_root_exit, sleep_until};
use process_wrap::std::{ChildWrapper, CommandWrap};
use std::io;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::CREATE_SUSPENDED;

/// Bound on confirming that a failed spawn's bound root has exited.
const FAILED_SPAWN_CLEANUP_BOUND: Duration = Duration::from_secs(2);

/// Spawn `command` through the configured Job Object spawner.
///
/// The owner installed by `configure` creates the job in the supervisor's
/// shared slot during `pre_spawn`, but only while the spawner has armed the
/// spawn; a direct `CommandWrap::spawn` is therefore refused before a job or
/// child exists. The spawner checks that slot before spawning, so a command
/// configured with another supervisor, or not configured at all, is refused
/// with [`io::ErrorKind::InvalidInput`] without starting a process. The
/// spawner then reapplies `CREATE_SUSPENDED` after every `pre_spawn` hook,
/// superseding any wrapper that sets creation flags (including `process-wrap`'s
/// optional `CreationFlags` wrapper), starts the child, and binds the raw
/// child to the job before any `post_spawn` or `wrap_child` hook can observe
/// it. If a hook fails after binding, the bound root is terminated and its
/// exit confirmed before the error is returned.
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
    let bound = AtomicBool::new(false);
    supervisor.spawn_armed.store(true, Ordering::Release);
    let result =
        command.spawn_with(|spawn_command| spawn_bound_root(supervisor, spawn_command, &bound));
    supervisor.spawn_armed.store(false, Ordering::Release);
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

/// Require the shared job, reapply suspension, spawn the root, and bind it.
///
/// `bound` is set only after the root has been assigned, resumed and recorded,
/// so a failure before binding is not mistaken for a bound root that needs
/// termination.
fn spawn_bound_root(
    supervisor: &Supervisor,
    command: &mut Command,
    bound: &AtomicBool,
) -> io::Result<Child> {
    let has_job = lock(&supervisor.job).is_some();
    if !has_job {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            concat!(
                "the command must be configured with this Supervisor; ",
                "call configure or configure_session on the command before spawning",
            ),
        ));
    }
    // `Command::creation_flags` replaces earlier flags and has no getter, so
    // this final application is what guarantees the root starts suspended
    // regardless of any `pre_spawn` wrapper that set creation flags later.
    command.creation_flags(CREATE_SUSPENDED.0);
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
