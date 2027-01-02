//! Windows Job Object ownership with active-process completion checks.

use process_wrap::std::{ChildWrapper, CommandWrap, CommandWrapper};
use std::io;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Command, ExitStatus};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicAccountingInformation, JobObjectExtendedLimitInformation,
    QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::Threading::CREATE_SUSPENDED;
use windows::core::PCWSTR;

#[path = "tree_windows_context.rs"]
mod context;
#[path = "tree_windows_control.rs"]
mod control;
#[path = "tree_windows_job.rs"]
mod job;
#[path = "supervisor_windows.rs"]
mod supervisor;
#[path = "tree_windows_threads.rs"]
mod threads;

use control::ProcessId;
use threads::resume_root_threads;

pub use supervisor::{Supervisor, TreeTermination};

#[derive(Debug, Clone)]
struct JobObjectOwner {
    /// The job shared with the supervisor and the child wrapper.
    ///
    /// One kernel handle is kept in this `Arc`, not one per owner. The job's
    /// `KILL_ON_JOB_CLOSE` backstop therefore fires when the command wrapper,
    /// the child wrapper, and the supervisor have all been dropped, rather
    /// than when any one of them is.
    job: Arc<Mutex<Option<OwnedHandle>>>,
    /// The root process identifier shared with the supervisor.
    root: Arc<Mutex<Option<u32>>>,
}

impl JobObjectOwner {
    const fn new(job: Arc<Mutex<Option<OwnedHandle>>>, root: Arc<Mutex<Option<u32>>>) -> Self {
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

    fn wrap_child(
        &mut self,
        mut child: Box<dyn ChildWrapper>,
        _core: &CommandWrap,
    ) -> io::Result<Box<dyn ChildWrapper>> {
        let process_id = child.id();
        let Some(borrowed) = child.process_handle() else {
            // Without a handle the suspended root cannot join the job, so
            // terminate it rather than leave it suspended.
            let _kill_result = child.start_kill();
            return Err(io::Error::other(
                "the spawned child exposes no process handle",
            ));
        };
        let process_handle = HANDLE(borrowed.as_raw_handle().cast());
        let job_guard = lock_job(&self.job);
        let job = job_guard
            .as_ref()
            .ok_or_else(|| io::Error::other("process-tree Job Object was not created"))?;
        // SAFETY: the retained private job and suspended child belong to this spawn.
        if let Err(error) = unsafe { AssignProcessToJobObject(as_handle(job), process_handle) } {
            // The root is still suspended and belongs to no job. Dropping it
            // would neither resume nor kill it, so terminate it explicitly
            // before reporting the assignment failure.
            let _kill_result = child.start_kill();
            return Err(windows_api_error(&error));
        }
        if let Err(error) = resume_root_threads(ProcessId::new(process_id)) {
            // The root is suspended inside the job. Returning without ending
            // the job would leave it suspended until the supervisor is
            // dropped, so terminate it before reporting the failure.
            // SAFETY: the retained private job owns only this command's tree.
            let _terminate = unsafe { TerminateJobObject(as_handle(job), 1) };
            return Err(error);
        }
        *lock_job_state(&self.root) = Some(process_id);
        drop(job_guard);
        Ok(Box::new(JobObjectChild {
            child,
            job: Arc::clone(&self.job),
            termination_requested: false,
            status: None,
            tree_completed: false,
        }))
    }
}

/// Configure a wrapped command to own a Windows Job Object.
///
/// The returned [`Supervisor`] shares the single owned job handle with the
/// command wrapper and the child wrapper. It can later terminate the job and
/// confirm through the job's aggregated accounting that no process in the
/// hierarchy remains.
pub fn configure(command: &mut CommandWrap) -> Supervisor {
    let supervisor = Supervisor::new();
    command.wrap(JobObjectOwner::new(
        supervisor.shared_job(),
        supervisor.shared_root(),
    ));
    supervisor
}

/// Configure a wrapped command for session isolation.
///
/// Windows has no session-scoped descendant boundary; the Job Object already
/// contains every descendant, so this is the same owner as [`configure`].
pub fn configure_session(command: &mut CommandWrap) -> Supervisor {
    configure(command)
}

/// Limit the next tree-completion scan by `deadline`.
///
/// The Job Object asks the kernel for its active-process count, which reads a
/// counter rather than scanning a process table, so no scan can spend a
/// budget of its own and the bound is accepted unchanged.
pub fn set_writer_scan_deadline(_child: &mut dyn ChildWrapper, _deadline: Instant) {}

fn lock_job(job: &Mutex<Option<OwnedHandle>>) -> MutexGuard<'_, Option<OwnedHandle>> {
    job.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Lock a shared root-state slot, recovering from a poisoned mutex.
fn lock_job_state<T>(state: &Mutex<T>) -> MutexGuard<'_, T> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn create_kill_on_close_job() -> io::Result<OwnedHandle> {
    // SAFETY: a null name requests a private unnamed Job Object.
    let raw_job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }
        .map_err(|error| windows_api_error(&error))?;
    // SAFETY: CreateJobObjectW returned a valid owned kernel handle.
    let job = unsafe { OwnedHandle::from_raw_handle(raw_job.0.cast()) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let information_size = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>())
        .map_err(io::Error::other)?;
    // SAFETY: `limits` is initialized and its size matches the selected information class.
    unsafe {
        SetInformationJobObject(
            as_handle(&job),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            information_size,
        )
    }
    .map_err(|error| windows_api_error(&error))?;
    Ok(job)
}

pub(super) fn windows_api_error(error: &windows::core::Error) -> io::Error {
    io::Error::other(error.to_string())
}

pub(super) fn as_handle(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle().cast())
}

#[derive(Debug)]
struct JobObjectChild {
    child: Box<dyn ChildWrapper>,
    /// The job shared with the supervisor that owns the tree.
    job: Arc<Mutex<Option<OwnedHandle>>>,
    termination_requested: bool,
    status: Option<ExitStatus>,
    tree_completed: bool,
}

/// The job's aggregated active-process count.
///
/// If the job is nested, Windows aggregates each child job's accounting into
/// its parent, so this count covers the whole tree beneath the owned job.
fn active_processes(job: &OwnedHandle) -> io::Result<u32> {
    let mut information = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
    let information_size = u32::try_from(size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>())
        .map_err(io::Error::other)?;
    // SAFETY: `information` is initialized writable storage of the expected class size.
    unsafe {
        QueryInformationJobObject(
            Some(as_handle(job)),
            JobObjectBasicAccountingInformation,
            (&raw mut information).cast(),
            information_size,
            None,
        )
    }
    .map_err(|error| windows_api_error(&error))?;
    Ok(information.ActiveProcesses)
}

impl JobObjectChild {
    fn active_processes(&self) -> io::Result<u32> {
        let job_guard = lock_job(&self.job);
        let job = job_guard
            .as_ref()
            .ok_or_else(|| io::Error::other("the owned Job Object handle is unavailable"))?;
        active_processes(job)
    }

    fn terminate_remaining(&mut self) -> io::Result<()> {
        if self.termination_requested {
            return Ok(());
        }
        let job_guard = lock_job(&self.job);
        let job = job_guard
            .as_ref()
            .ok_or_else(|| io::Error::other("the owned Job Object handle is unavailable"))?;
        if active_processes(job)? > 0 {
            // SAFETY: the retained Job Object handle names only this command's owned tree.
            unsafe { TerminateJobObject(as_handle(job), 1) }
                .map_err(|error| windows_api_error(&error))?;
        }
        drop(job_guard);
        self.termination_requested = true;
        Ok(())
    }
}

impl ChildWrapper for JobObjectChild {
    fn inner(&self) -> &dyn ChildWrapper {
        self.child.as_ref()
    }

    fn inner_mut(&mut self) -> &mut dyn ChildWrapper {
        self.child.as_mut()
    }

    fn into_inner(self: Box<Self>) -> Box<dyn ChildWrapper> {
        self.child
    }

    fn process_handle(&self) -> Option<BorrowedHandle<'_>> {
        self.child.process_handle()
    }

    fn start_kill(&mut self) -> io::Result<()> {
        self.terminate_remaining()
    }

    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.tree_completed {
            return Ok(self.status);
        }
        if self.status.is_none() {
            self.status = self.child.try_wait()?;
        }
        let Some(status) = self.status else {
            return Ok(None);
        };
        self.terminate_remaining()?;
        if self.active_processes()? == 0 {
            self.tree_completed = true;
            return Ok(Some(status));
        }
        Ok(None)
    }

    fn wait(&mut self) -> io::Result<ExitStatus> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "unbounded process-tree wait is unsupported; poll under an operation deadline",
        ))
    }
}
