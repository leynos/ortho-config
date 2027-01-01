//! Job Object assignment and retained root identity for a spawned command.
//!
//! The owner binds the Job Object to the child returned by the spawner, inside
//! the `post_spawn` hook that runs before any wrapper's `wrap_child`. It
//! duplicates the suspended root's process handle and records the identifier
//! read from that handle, so a caller-supplied wrapper cannot substitute the
//! process that is assigned to the job, resumed or observed.

use super::control::process_id_of;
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
}

impl JobObjectOwner {
    /// Share registration with the supervisor.
    pub(super) const fn new(
        job: Arc<Mutex<Option<OwnedHandle>>>,
        root: Arc<Mutex<Option<RootHandle>>>,
    ) -> Self {
        Self { job, root }
    }
}

impl CommandWrapper for JobObjectOwner {
    fn pre_spawn(&mut self, command: &mut Command, _core: &CommandWrap) -> io::Result<()> {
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
        drop(slot);
        command.creation_flags(CREATE_SUSPENDED.0);
        Ok(())
    }

    #[expect(
        unsafe_code,
        reason = "AssignProcessToJobObject requires borrowed kernel handles"
    )]
    fn post_spawn(
        &mut self,
        _command: &mut Command,
        child: &mut Child,
        _core: &CommandWrap,
    ) -> io::Result<()> {
        // `post_spawn` receives the `Child` returned by the spawner itself,
        // before any wrapper's `wrap_child` runs. Binding here, rather than
        // through the wrapper chain or `id` in `wrap_child`, keeps an earlier
        // wrapper from substituting another process that would be assigned to
        // the job, resumed, or recorded as the root.
        let process_handle = HANDLE(child.as_raw_handle().cast());
        let job_guard = lock_job(&self.job);
        let job = job_guard
            .as_ref()
            .ok_or_else(|| io::Error::other("process-tree Job Object was not created"))?;
        // SAFETY: the retained private job and suspended child belong to this spawn.
        if let Err(error) = unsafe { AssignProcessToJobObject(as_handle(job), process_handle) } {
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
                let _terminate = terminate_job(job);
                return Err(error);
            }
        };
        // Read the identifier from the retained handle so the recorded root
        // and the handle observed for exit name the same process.
        let process_id = match process_id_of(&retained) {
            Ok(process_id) => process_id,
            Err(error) => {
                let _terminate = terminate_job(job);
                return Err(error);
            }
        };
        if let Err(error) = resume_root_threads(process_id) {
            // The root is suspended inside the job. Returning without ending
            // the job would leave it suspended until the supervisor is
            // dropped, so terminate it before reporting the failure.
            let _terminate = terminate_job(job);
            return Err(error);
        }
        *lock_job_state(&self.root) = Some(RootHandle::new(process_id.raw(), retained));
        drop(job_guard);
        Ok(())
    }

    fn wrap_child(
        &mut self,
        child: Box<dyn ChildWrapper>,
        _core: &CommandWrap,
    ) -> io::Result<Box<dyn ChildWrapper>> {
        Ok(Box::new(JobObjectChild {
            child,
            job: Arc::clone(&self.job),
            termination_requested: false,
            status: None,
            tree_completed: false,
        }))
    }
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
