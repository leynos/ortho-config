//! Binding the spawned root to its Job Object before any wrapper hook runs.
//!
//! The spawner closure runs after every `pre_spawn` hook and before any
//! `post_spawn` or `wrap_child` hook. Before the hook chain the spawner opens
//! an invocation lease on the supervisor; the command's owner acknowledges
//! that exact invocation in `pre_spawn` after creating the job in the
//! supervisor's slot, and a direct `CommandWrap::spawn` finds no open lease
//! and is refused before a job or child exists. The spawner consumes the
//! acknowledgement before starting the child, so an unconfigured command
//! handed a supervisor that already owns a tree is refused without starting a
//! process or changing supervision state. It then reapplies
//! `CREATE_SUSPENDED`, starts the child, assigns the raw child to the job and
//! records the retained root handle. If a later hook fails after binding,
//! cleanup is attempted: on success the bound root is terminated and its exit
//! confirmed before the hook error is returned. If that cleanup fails, the
//! returned error keeps the hook failure's kind and reports both failures, and
//! termination remains unconfirmed because job termination may have failed or
//! exit observation may have failed or timed out. If a later hook unwinds
//! after binding, cleanup is attempted: the spawner attempts to terminate the
//! bound root and confirm its exit before resuming the original panic; a
//! cleanup failure is reported through `tracing` and the panic still resumes,
//! leaving termination unconfirmed.

use super::super::owner::bind_spawned_root;
use super::super::{active_processes, terminate_job};
use super::{Supervisor, lock, observe_root_exit, sleep_until};
use process_wrap::std::{ChildWrapper, CommandWrap};
use std::any::Any;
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
/// The owner installed by `configure` acknowledges the invocation lease in
/// `pre_spawn` by creating the job in the supervisor's shared slot, but only
/// while the spawner holds that lease; a direct `CommandWrap::spawn`
/// therefore finds no open lease and is refused before a job or child exists.
/// The spawner consumes the acknowledgement for this invocation before
/// starting a process, so a command configured with another supervisor, not
/// configured at all, or handed a supervisor that already owns a tree is
/// refused with [`io::ErrorKind::InvalidInput`] without starting a process or
/// changing supervision state. The spawner then reapplies `CREATE_SUSPENDED`
/// after every `pre_spawn` hook, superseding any wrapper that sets creation
/// flags (including `process-wrap`'s optional `CreationFlags` wrapper), starts
/// the child, and binds the raw child to the job before any `post_spawn` or
/// `wrap_child` hook can observe it. If a hook fails after binding, cleanup is
/// attempted: on success the bound root is terminated and its exit confirmed
/// before the hook error is returned. If that cleanup fails, the returned
/// error keeps the hook failure's kind and reports both the hook failure and
/// the cleanup failure, and termination remains unconfirmed because job
/// termination may have failed or exit observation may have failed or timed
/// out. If a hook unwinds after binding, cleanup is attempted: the spawner
/// attempts to terminate the bound root and confirm its exit before resuming
/// the original panic. A cleanup failure on the unwind path is reported
/// through `tracing` and the panic still resumes, so termination remains
/// unconfirmed.
///
/// # Errors
///
/// Returns an error when the command is not configured with `supervisor` or
/// its owner did not acknowledge this invocation, or the spawn or a wrapper
/// hook fails; a hook failure after binding also carries the outcome of the
/// bound-root cleanup described above.
pub(in crate::tree) fn spawn_command(
    supervisor: &Supervisor,
    command: &mut CommandWrap,
) -> io::Result<Box<dyn ChildWrapper>> {
    let command_address = std::ptr::from_ref(command) as usize;
    let invocation = supervisor.spawn_lease.open(command_address)?;
    let bound = AtomicBool::new(false);
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        command.spawn_with(|spawn_command| {
            spawn_bound_root(supervisor, spawn_command, &invocation, &bound)
        })
    }));
    // `invocation` drops here, returning the lease to idle on every path,
    // including a hook that unwound.
    let result = match outcome {
        Ok(result) => result,
        Err(payload) => cleanup_after_unwind(supervisor, &bound, payload),
    };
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

/// Terminate a bound root after a hook unwound, then resume the original panic.
///
/// `process-wrap` runs `post_spawn` and `wrap_child` hooks after the spawner
/// returns, and a panicking hook unwinds through `CommandWrap::spawn_with`
/// instead of returning an error. Without cleanup the bound root would keep
/// running until the caller drops the last Job Object owner, so cleanup is
/// attempted while the panic is held: the spawner attempts to terminate the
/// job and confirm its exit before resuming the panic. The panic resume cannot
/// return an error, so a cleanup failure is reported through `tracing` and the
/// original payload still resumes unchanged; termination then remains
/// unconfirmed and the root may still be running.
fn cleanup_after_unwind(
    supervisor: &Supervisor,
    bound: &AtomicBool,
    payload: Box<dyn Any + Send>,
) -> ! {
    if bound.load(Ordering::Acquire)
        && let Err(cleanup_error) = terminate_bound_root(supervisor)
    {
        report_cleanup_failure(&cleanup_error);
    }
    std::panic::resume_unwind(payload)
}

/// Report a failed post-unwind cleanup.
///
/// The panic path cannot return an error, so a failed termination is reported
/// as a structured event before the hook's panic resumes.
fn report_cleanup_failure(cleanup_error: &io::Error) {
    tracing::warn!(
        error = %cleanup_error,
        "terminating the bound root after an unwinding spawn hook failed"
    );
}

/// Require this invocation's acknowledgement, reapply suspension, spawn, and bind.
///
/// `bound` is set only after the root has been assigned, resumed and recorded,
/// so a failure before binding is not mistaken for a bound root that needs
/// termination. The acknowledgement is consumed before `Command::spawn`, so a
/// refused invocation starts no process and leaves the shared job and root
/// slots unchanged.
fn spawn_bound_root(
    supervisor: &Supervisor,
    command: &mut Command,
    invocation: &super::super::lease::SpawnInvocation<'_>,
    bound: &AtomicBool,
) -> io::Result<Child> {
    if !invocation.consume_acknowledgement() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            concat!(
                "the command must be configured with this Supervisor; ",
                "call configure or configure_session on the command before spawning, ",
                "and create a new CommandWrap and Supervisor for each spawn",
            ),
        ));
    }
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
    let mut bound_root = false;
    bind_spawned_root(
        &supervisor.job,
        &supervisor.root,
        &mut child,
        &mut bound_root,
    )?;
    if !bound_root {
        return Err(io::Error::other(concat!(
            "the spawned root was not bound to the Job Object; ",
            "refusing to return an unowned child",
        )));
    }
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
