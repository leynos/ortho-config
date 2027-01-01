//! Job Object assignment and retained root identity for a spawned command.
//!
//! The supervisor's spawner opens a fresh invocation lease before the hook
//! chain runs. The owner acknowledges exactly that invocation in `pre_spawn`,
//! creates the private Job Object for it, and returns the recorded root slot
//! to the spawner only through the spawner-owned slot the owner shares. The
//! spawner consumes the acknowledgement and checks that the acknowledgement
//! belongs to it before reapplying `CREATE_SUSPENDED`, starting the child and
//! binding the raw child ([`bind_spawned_root`]) before any `post_spawn` or
//! `wrap_child` hook can observe it. Binding duplicates the suspended root's
//! process handle and records the identifier read from that handle, so a
//! caller-supplied wrapper cannot replace, substitute, suspend or observe a
//! different process. A direct `CommandWrap::spawn` finds no open lease and is
//! refused in `pre_spawn`, before a job, a suspended root, or any later
//! failing hook exists.

use super::control::process_id_of;
use super::lease::SpawnLease;
use super::threads::resume_root_threads;
use super::{
    JobObjectChild, RootHandle, as_handle, create_kill_on_close_job, lock_job, lock_job_state,
    terminate_job, windows_api_error,
};
use process_wrap::std::{ChildWrapper, CommandWrap, CommandWrapper};
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE};
use windows::Win32::System::JobObjects::AssignProcessToJobObject;
use windows::Win32::System::Threading::{CREATE_SUSPENDED, GetCurrentProcess};

/// Install a private job before the child starts running.
#[derive(Debug, Clone)]
pub(super) struct JobObjectOwner {
    /// The job shared with the supervisor and the child wrapper.
    ///
    /// One kernel handle is kept in this `Arc`, not one per owner. The job's
    /// `KILL_ON_JOB_CLOSE` backstop therefore fires when the command wrapper,
    /// the child wrapper, and the supervisor have all been dropped, rather
    /// than when any one of them is.
    job: Arc<Mutex<Option<OwnedHandle>>>,
    /// The root process identifier and retained handle shared with the
    /// supervisor.
    root: Arc<Mutex<Option<RootHandle>>>,
    /// The supervisor's invocation lease, shared so this owner can
    /// acknowledge the one invocation the matching spawner opened.
    lease: Arc<SpawnLease>,
}

impl JobObjectOwner {
    /// Share registration with the supervisor.
    pub(super) const fn new(
        job: Arc<Mutex<Option<OwnedHandle>>>,
        root: Arc<Mutex<Option<RootHandle>>>,
        lease: Arc<SpawnLease>,
    ) -> Self {
        Self { job, root, lease }
    }
}

impl CommandWrapper for JobObjectOwner {
    fn pre_spawn(&mut self, command: &mut Command, core: &CommandWrap) -> io::Result<()> {
        // Bind the acknowledgement to the hook chain that is actually running:
        // `process-wrap` passes the `CommandWrap` being spawned, so a
        // re-entrant spawn through another configured command's owner, whose
        // hook chain is a different `CommandWrap`, cannot acknowledge this
        // invocation.
        let command_address = std::ptr::from_ref(core) as usize;
        let Some(token) = self.lease.armed_token(command_address) else {
            // A direct `CommandWrap::spawn` does not run the supervisor's
            // spawner, so no invocation lease is open. Refuse before creating
            // a job or starting a suspended root: a later failing `post_spawn`
            // hook returns before `wrap_child`, so refusing there would leave
            // the root running outside the job.
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                concat!(
                    "a tree-configured command must be spawned through the ",
                    "configured Supervisor so its root is bound to the Job Object",
                ),
            ));
        };
        // Neither `JOB_OBJECT_LIMIT_BREAKAWAY_OK` nor
        // `JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK` is set, and the spawn passes
        // no `CREATE_BREAKAWAY_FROM_JOB` flag. A descendant therefore cannot
        // leave this job, and a nested job it creates stays in the hierarchy.
        // On Windows 8 and later the nested assignment succeeds; on older
        // hosts `AssignProcessToJobObject` fails and the spawn fails closed
        // rather than leaving a tree nobody owns.
        let mut slot = lock_job(&self.job);
        if slot.is_some() {
            // A second spawn would replace the first child's job identity and
            // close its job. A configured command owns one tree; callers that
            // need another tree create another `CommandWrap`.
            return Err(io::Error::other(concat!(
                "a configured command already owns a Job Object; ",
                "create a new CommandWrap for each spawn",
            )));
        }
        *slot = Some(create_kill_on_close_job()?);
        if lock_job_state(&self.root).is_some() {
            // A recorded root without a job slot would still be overwritten by
            // binding; refuse before acknowledging the invocation.
            *slot = None;
            return Err(io::Error::other(concat!(
                "the supervisor already records a root; ",
                "create a new CommandWrap and Supervisor for each spawn",
            )));
        }
        drop(slot);
        // Acknowledge only after the job exists, so an invocation that cannot
        // create its job is never accepted by the spawner. Undo the job if the
        // lease is no longer armed for this token, leaving supervision state
        // unchanged for a refused spawn.
        if let Err(error) = self.lease.acknowledge(token, command_address) {
            *lock_job(&self.job) = None;
            return Err(error);
        }
        command.creation_flags(CREATE_SUSPENDED.0);
        Ok(())
    }

    fn wrap_child(
        &mut self,
        mut child: Box<dyn ChildWrapper>,
        _core: &CommandWrap,
    ) -> io::Result<Box<dyn ChildWrapper>> {
        if lock_job_state(&self.root).is_none() {
            // The spawner opened an invocation lease but no root was recorded, for
            // example because binding failed before the hook chain resumed.
            // Terminate the still-suspended child rather than returning a
            // child the Job Object does not own.
            let _kill_result = child.start_kill();
            return Err(io::Error::other(concat!(
                "the spawned root was never bound to the Job Object; ",
                "refusing to return an unowned child",
            )));
        }
        Ok(Box::new(JobObjectChild {
            child,
            job: Arc::clone(&self.job),
            root: Arc::clone(&self.root),
            termination_requested: false,
            status: None,
            tree_completed: false,
        }))
    }
}

/// Assign the spawned root to the job, retain its handle, and resume it.
///
/// The spawner calls this immediately after `Command::spawn`, while the root
/// is still suspended and before any wrapper hook can observe or replace it.
/// A failure after the assignment terminates the job so the caller's
/// swallowed `Child` cannot leave a process outside the job. `bound` reports
/// whether the root was recorded before the call returned.
#[expect(
    unsafe_code,
    reason = "AssignProcessToJobObject requires borrowed kernel handles"
)]
pub(super) fn bind_spawned_root(
    job: &Mutex<Option<OwnedHandle>>,
    root: &Mutex<Option<RootHandle>>,
    child: &mut Child,
    bound: &mut bool,
) -> io::Result<()> {
    let process_handle = HANDLE(child.as_raw_handle().cast());
    let job_guard = lock_job(job);
    let Some(job_handle) = job_guard.as_ref() else {
        // The spawner checked the shared slot, so this only guards a direct
        // caller. A suspended child dropped here would survive its jobless
        // spawn, so terminate it before reporting the missing job.
        let _kill_result = child.kill();
        return Err(io::Error::other("process-tree Job Object was not created"));
    };
    // SAFETY: the retained private job and suspended child belong to this spawn.
    if let Err(error) = unsafe { AssignProcessToJobObject(as_handle(job_handle), process_handle) } {
        // The root is still suspended and belongs to no job. Dropping it
        // would neither resume nor kill it, so terminate it explicitly
        // before reporting the assignment failure.
        let _kill_result = child.kill();
        return Err(windows_api_error(&error));
    }
    // Duplicate the root handle while it is still suspended and unreaped,
    // so it can only refer to the process this spawn created.
    let retained = match duplicate_root(process_handle) {
        Ok(retained) => retained,
        Err(error) => {
            let _terminate = terminate_job(job_handle);
            return Err(error);
        }
    };
    // Read the identifier from the retained handle so the recorded root
    // and the handle observed for exit name the same process.
    let process_id = match process_id_of(&retained) {
        Ok(process_id) => process_id,
        Err(error) => {
            let _terminate = terminate_job(job_handle);
            return Err(error);
        }
    };
    if let Err(error) = resume_root_threads(process_id) {
        // The root is suspended inside the job. Returning without ending
        // the job would leave it suspended until the supervisor is
        // dropped, so terminate it before reporting the failure.
        let _terminate = terminate_job(job_handle);
        return Err(error);
    }
    *lock_job_state(root) = Some(RootHandle::new(process_id.raw(), retained));
    *bound = true;
    drop(job_guard);
    Ok(())
}

/// Duplicate the spawned root's process handle for independent observation.
///
/// The child is suspended until [`resume_root_threads`] runs, and it has not
/// been reaped, so the borrowed handle still refers to the spawned root only.
#[expect(
    unsafe_code,
    reason = "DuplicateHandle creates a new owned local handle"
)]
fn duplicate_root(process: HANDLE) -> io::Result<OwnedHandle> {
    let mut local = HANDLE::default();
    // SAFETY: `GetCurrentProcess` is always valid and the spawned child is
    // borrowed for the duration of this call. DuplicateHandle writes a fresh
    // owned local handle on success.
    unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            process,
            GetCurrentProcess(),
            &raw mut local,
            0,
            false,
            DUPLICATE_SAME_ACCESS,
        )
    }
    .map_err(|error| windows_api_error(&error))?;
    // SAFETY: successful duplication transferred unique ownership to us.
    Ok(unsafe { OwnedHandle::from_raw_handle(local.0) })
}
