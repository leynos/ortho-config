//! Windows Job Object ownership with active-process completion checks.

use process_wrap::std::ChildWrapper;
use std::io;
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle};
use std::process::ExitStatus;
use std::sync::{Arc, Mutex, MutexGuard};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::{
    CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicAccountingInformation,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject,
};
use windows::core::PCWSTR;

#[path = "tree_windows_context.rs"]
mod context;
#[path = "tree_windows_control.rs"]
mod control;
#[path = "tree_windows_job.rs"]
mod job;
#[path = "tree_windows_lease.rs"]
mod lease;
#[path = "tree_windows_owner.rs"]
mod owner;
#[path = "supervisor_windows.rs"]
mod supervisor;
#[path = "tree_windows_threads.rs"]
mod threads;

use owner::JobObjectOwner;
use process_wrap::std::CommandWrap;

pub use supervisor::{Supervisor, TreeTermination};

/// The recorded root process identifier and a retained handle to its process.
///
/// The handle is duplicated from the raw spawned child by the configured
/// spawner before any `post_spawn` or `wrap_child` hook runs, and is owned by
/// the supervisor, so exit observation and the root identifier do not depend
/// on a caller-supplied wrapper's `try_wait`, `id` or `inner`.
#[derive(Debug)]
pub(super) struct RootHandle {
    /// The root process identifier, read from the retained handle.
    pid: u32,
    /// A retained process handle used to observe exit.
    handle: OwnedHandle,
}

impl RootHandle {
    /// Pair a recorded identifier with its retained process handle.
    ///
    /// The identifier must be the one bound to `handle`, for example a value
    /// returned by [`process_id_of`] for that handle.
    pub(super) const fn new(pid: u32, handle: OwnedHandle) -> Self {
        Self { pid, handle }
    }

    /// The recorded root identifier.
    pub(super) const fn pid(&self) -> u32 {
        self.pid
    }

    /// A fresh duplicate of the retained handle, or an error when the handle
    /// can no longer be duplicated.
    pub(super) fn handle(&self) -> io::Result<OwnedHandle> {
        self.handle.try_clone()
    }
}

/// Configure a wrapped command to own a Windows Job Object.
///
/// The returned [`Supervisor`] shares the single owned job handle with the
/// command wrapper and the child wrapper. Spawn the command through [`spawn`]
/// rather than `CommandWrap::spawn`; a direct spawn finds no open spawn lease
/// and is refused in `pre_spawn` before a job or a child exists. The spawner
/// opens an invocation lease on the supervisor, and the command's owner
/// acknowledges that exact invocation in `pre_spawn` after creating the job
/// in the supervisor's slot. The spawner requires that acknowledgement for its
/// own invocation before starting a process, so an unconfigured command
/// handed a supervisor that already owns a tree is refused before a process
/// starts or supervision state changes. After every `pre_spawn` hook the
/// spawner reapplies `CREATE_SUSPENDED` (superseding any wrapper that sets
/// creation flags, including `process-wrap`'s optional `CreationFlags`
/// wrapper), and it binds the raw child to the job before any `post_spawn` or
/// `wrap_child` hook runs. The supervisor can later terminate the job and
/// confirm through the job's aggregated accounting that no process in the
/// hierarchy remains.
pub fn configure(command: &mut CommandWrap) -> Supervisor {
    let supervisor = Supervisor::new();
    command.wrap(JobObjectOwner::new(
        supervisor.shared_job(),
        supervisor.shared_root(),
        supervisor.shared_spawn_lease(),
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

/// Spawn a configured command through the supervisor's Job Object spawner.
///
/// The command must have been configured by [`configure`] or
/// [`configure_session`] with the same supervisor. The spawner opens an
/// invocation lease on the supervisor; the command's owner acknowledges that
/// exact invocation in `pre_spawn` after creating the job in the supervisor's
/// slot, and the spawner consumes the acknowledgement before starting a
/// process. A command without that acknowledgement for this invocation, such
/// as an unconfigured command or one configured with another supervisor, is
/// refused with [`io::ErrorKind::InvalidInput`] before a process starts or
/// supervision state changes. After every `pre_spawn` hook the spawner
/// reapplies `CREATE_SUSPENDED` (superseding any wrapper that sets creation
/// flags, including `process-wrap`'s optional `CreationFlags` wrapper), and
/// it binds the raw child to the job before any `post_spawn` or `wrap_child`
/// hook runs. If a hook fails after binding, cleanup is attempted: on success
/// the bound root is terminated and its exit confirmed before the hook error is
/// returned. If that cleanup fails, the returned error keeps the hook error's
/// kind and reports both the hook failure and the cleanup failure, and
/// termination remains unconfirmed because job termination may have failed or
/// exit observation may have failed or timed out. If a hook unwinds after
/// binding, cleanup is attempted: the spawner attempts to terminate the bound
/// root and confirm its exit before resuming the original panic. If that
/// cleanup fails, the failure is reported through `tracing` and the original
/// panic still resumes, so the root's termination remains unconfirmed.
///
/// # Errors
///
/// Returns an error when the command is not configured with `supervisor` or
/// its owner did not acknowledge this invocation, or the spawn or a wrapper
/// hook fails; a hook failure after binding also carries the outcome of the
/// bound-root cleanup described above.
pub fn spawn(
    command: &mut CommandWrap,
    supervisor: &Supervisor,
) -> io::Result<Box<dyn ChildWrapper>> {
    supervisor::spawn_command(supervisor, command)
}

/// Recover the retained job even after a panic.
pub(super) fn lock_job(job: &Mutex<Option<OwnedHandle>>) -> MutexGuard<'_, Option<OwnedHandle>> {
    job.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Lock a shared root-state slot, recovering from a poisoned mutex.
pub(super) fn lock_job_state<T>(state: &Mutex<T>) -> MutexGuard<'_, T> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Create a private job that ends its tree on final close.
#[expect(unsafe_code, reason = "CreateJobObjectW returns a raw owning handle")]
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

/// Retain the diagnostic returned by the native API.
pub(super) fn windows_api_error(error: &windows::core::Error) -> io::Error {
    io::Error::other(error.to_string())
}

/// Borrow a native handle for the duration of a call.
pub(super) fn as_handle(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle().cast())
}

/// Retain root status until all descendants have exited.
#[derive(Debug)]
struct JobObjectChild {
    /// Root command managed by process-wrap.
    child: Box<dyn ChildWrapper>,
    /// The job shared with the supervisor that owns the tree.
    job: Arc<Mutex<Option<OwnedHandle>>>,
    /// The retained root slot shared with the supervisor and spawner.
    ///
    /// The child wrapper observes this handle rather than the caller-supplied
    /// inner wrapper's `try_wait`, so a wrapper registered before `configure`
    /// cannot fabricate a root exit and trigger job termination while the real
    /// root is alive.
    root: Arc<Mutex<Option<RootHandle>>>,
    /// Whether the wrapper requested tree shutdown.
    termination_requested: bool,
    /// Recorded root status while waiting for descendants.
    status: Option<ExitStatus>,
    /// Whether the job has drained.
    tree_completed: bool,
}

/// The job's aggregated active-process count.
///
/// If the job is nested, Windows aggregates each child job's accounting into
/// its parent, so this count covers the whole tree beneath the owned job.
#[expect(
    unsafe_code,
    reason = "QueryInformationJobObject writes native accounting data"
)]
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
    /// Query the registered job for remaining members.
    fn active_processes(&self) -> io::Result<u32> {
        let job_guard = lock_job(&self.job);
        let job = job_guard
            .as_ref()
            .ok_or_else(|| io::Error::other("the owned Job Object handle is unavailable"))?;
        active_processes(job)
    }

    /// Terminate surviving descendants after root exit.
    fn terminate_remaining(&mut self) -> io::Result<()> {
        if self.termination_requested {
            return Ok(());
        }
        let job_guard = lock_job(&self.job);
        let job = job_guard
            .as_ref()
            .ok_or_else(|| io::Error::other("the owned Job Object handle is unavailable"))?;
        if active_processes(job)? > 0 {
            terminate_job(job)?;
        }
        drop(job_guard);
        self.termination_requested = true;
        Ok(())
    }

    /// Read the retained root handle's exit status once it has signalled.
    ///
    /// The retained handle is the authority for root exit and for the reported
    /// status. A caller-supplied inner wrapper may fabricate `try_wait` success
    /// while the real root is alive, so its result is never consulted before
    /// the root has exited and never supplies the returned status.
    fn observed_root_status(&self) -> io::Result<Option<ExitStatus>> {
        let root_guard = lock_job_state(&self.root);
        let root = root_guard.as_ref().ok_or_else(|| {
            io::Error::other("the retained root handle is unavailable; no spawn completed")
        })?;
        supervisor::observe_root_status(&root.handle)
    }

    /// Poll the retained root handle without consulting the inner wrapper.
    ///
    /// Until the retained root handle signals, the tree cannot be complete: a
    /// fabricated `try_wait` result must neither terminate the job nor return a
    /// status. Once the root has exited, the remaining members are terminated
    /// and the tree completes only when the job's aggregated count reaches zero.
    fn poll_root(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.tree_completed {
            return Ok(self.status);
        }
        if self.status.is_none() {
            self.status = self.observed_root_status()?;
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
        self.poll_root()
    }

    fn wait(&mut self) -> io::Result<ExitStatus> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "unbounded process-tree wait is unsupported; poll under an operation deadline",
        ))
    }
}

/// Request termination of the private job retained by the supervisor.
#[expect(unsafe_code, reason = "TerminateJobObject requires a live job handle")]
fn terminate_job(job: &OwnedHandle) -> io::Result<()> {
    // SAFETY: the retained job owns only the supervised command's tree.
    unsafe { TerminateJobObject(as_handle(job), 1) }.map_err(|error| windows_api_error(&error))
}
