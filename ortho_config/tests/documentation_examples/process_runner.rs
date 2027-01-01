//! Bounded subprocess execution for executable documentation tests.
//!
//! This module owns subprocess trees, operation deadlines, and output capture.
//! Callers remain responsible for command construction and environment policy.

#[path = "process_runner_cleanup.rs"]
pub(crate) mod cleanup;

#[path = "process_runner_diagnostics.rs"]
mod diagnostics;

#[path = "process_runner_policy.rs"]
mod process_policy;

#[path = "process_runner_wait.rs"]
pub(crate) mod wait;

pub(crate) use test_helpers::process::capture;
pub(crate) use test_helpers::process::spawn_guard;
pub(crate) use test_helpers::process::tree;

use diagnostics::{capture_snapshots, environment_evidence, stream_bytes, workspace_identity};
pub(crate) use process_policy::Policy;
use wait::{DeadlineExceeded, WaitProcess, wait_for_exit};

use anyhow::{Context, Result, anyhow};
use capture::Reader;
use process_wrap::std::{ChildWrapper, CommandWrap};
use spawn_guard::SpawnGuard;
use std::error::Error as StdError;
use std::fmt;
use std::io;
use std::process::{Command, ExitStatus, Output, Stdio};
use std::time::{Duration, Instant};

pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(10);

struct RunContext {
    operation: String,
    workspace: String,
    environment: String,
    started: Instant,
    deadline: Instant,
    policy: Policy,
    process_id: u32,
}

pub(crate) struct RunHooks<Observer, Poll, Kill> {
    /// The standard input the child inherits, or the silent default.
    ///
    /// Only the identifier-artefact fixture supplies one: the target lease must
    /// outlive an interrupted build, and an inherited handle is what keeps the
    /// lock held by the compilers that survive the helper.
    pub(crate) stdin: Option<Stdio>,
    pub(crate) observer: Observer,
    pub(crate) poll: Poll,
    pub(crate) kill: Kill,
    /// Runs after the operation deadline is fitted and before the child is
    /// spawned. Tests use it to model work that consumes the budget; the
    /// deadline was already fixed at `started`, so the delay cannot extend it.
    pub(crate) before_spawn: BeforeSpawn,
}

/// A hook invoked after the operation deadline is fitted, before spawning.
pub(crate) type BeforeSpawn = fn(&mut Command);

/// An operation's policy, with the point from which its deadline counts.
pub(crate) struct Timing<Origin> {
    pub(crate) policy: Policy,
    /// Receives the instant the run began and returns the instant the deadline
    /// counts from. It runs once the output readers are draining, so it may
    /// block until the child reports that it is ready.
    pub(crate) deadline_origin: Origin,
}

#[derive(Clone, Copy)]
pub(crate) struct Operation<'a>(pub(crate) &'a str);

#[derive(Debug)]
struct IncompleteCleanup;

/// Identify deadline exhaustion without parsing a diagnostic string.
pub(crate) fn deadline_exceeded(error: &anyhow::Error) -> bool {
    error.downcast_ref::<DeadlineExceeded>().is_some()
}

impl fmt::Display for IncompleteCleanup {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("owned subprocess cleanup incomplete")
    }
}

impl StdError for IncompleteCleanup {}

/// Report whether an error left owned subprocess cleanup unconfirmed.
pub(crate) fn cleanup_incomplete(error: &anyhow::Error) -> bool {
    error.downcast_ref::<IncompleteCleanup>().is_some()
}

/// Mark an error whose owned subprocess cleanup was not confirmed.
///
/// Callers outside this module use the same marker so a failure remains
/// classifiable through [`cleanup_incomplete`] without inspecting its text.
pub(crate) fn incomplete_cleanup(error: anyhow::Error) -> anyhow::Error {
    error.context(IncompleteCleanup)
}

/// Run a command while applying an explicit operation and cleanup policy.
pub(crate) fn run_with_policy(
    command: &mut Command,
    operation: Operation<'_>,
    policy: Policy,
) -> Result<Output> {
    run_with_observer(command, operation, policy, |_| {})
}

/// Run a command and observe stdout chunks while they are drained.
///
/// The observer sees all stdout bytes, including bytes beyond the retained
/// capture limit. It must return promptly because it shares the drain thread.
pub(crate) fn run_with_observer<Observer>(
    command: &mut Command,
    operation: Operation<'_>,
    policy: Policy,
    observer: Observer,
) -> Result<Output>
where
    Observer: FnMut(&[u8]) + Send + 'static,
{
    run_with_hooks(
        command,
        operation,
        policy,
        RunHooks {
            stdin: None,
            observer,
            poll: poll_child,
            kill: kill_child,
            before_spawn: no_before_spawn,
        },
    )
}

/// A before-spawn hook that does nothing.
pub(crate) const fn no_before_spawn(_command: &mut Command) {}

/// Poll a wrapped child without reaping it.
pub(crate) fn poll_child(child: &mut dyn ChildWrapper) -> io::Result<Option<ExitStatus>> {
    child.try_wait()
}

/// Terminate a wrapped child and everything it owns.
pub(crate) fn kill_child(child: &mut dyn ChildWrapper) -> io::Result<()> {
    child.start_kill()
}

/// Run a command with explicit hooks.
///
/// The child's standard input comes from the hooks: the silent default unless
/// the caller supplied a handle to inherit. Only the identifier-artefact
/// fixture does, because the target lease must outlive an interrupted build.
pub(crate) fn run_with_hooks<Observer, Poll, Kill>(
    command: &mut Command,
    operation: Operation<'_>,
    policy: Policy,
    hooks: RunHooks<Observer, Poll, Kill>,
) -> Result<Output>
where
    Observer: FnMut(&[u8]) + Send + 'static,
    Poll: FnMut(&mut dyn ChildWrapper) -> io::Result<Option<ExitStatus>>,
    Kill: FnMut(&mut dyn ChildWrapper) -> io::Result<()>,
{
    let timing = Timing {
        policy,
        deadline_origin: std::convert::identity,
    };
    run_with_timing(command, operation, timing, hooks)
}

/// Run a command with explicit hooks and choose when its deadline starts.
pub(crate) fn run_with_timing<Observer, Poll, Kill, Origin>(
    command: &mut Command,
    Operation(operation_name): Operation<'_>,
    timing: Timing<Origin>,
    hooks: RunHooks<Observer, Poll, Kill>,
) -> Result<Output>
where
    Observer: FnMut(&[u8]) + Send + 'static,
    Poll: FnMut(&mut dyn ChildWrapper) -> io::Result<Option<ExitStatus>>,
    Kill: FnMut(&mut dyn ChildWrapper) -> io::Result<()>,
    Origin: FnOnce(Instant) -> Instant,
{
    let Timing {
        policy,
        deadline_origin,
    } = timing;
    let RunHooks {
        stdin,
        observer,
        poll,
        mut kill,
        before_spawn,
    } = hooks;
    let started = Instant::now();
    let (fitted, deadline) = wait::fit_start(policy, started, operation_name)?;
    let workspace = workspace_identity(command, std::env::current_dir);
    let environment = environment_evidence(command);

    before_spawn(command);
    if Instant::now() >= deadline {
        return Err(wait::refused_start(policy, operation_name));
    }
    let child = spawn_captured(command, stdin)
        .with_context(|| format!("{operation_name}: start subprocess"))?;
    let process_id = child.id();
    let mut context = RunContext {
        operation: operation_name.to_owned(),
        workspace,
        environment,
        started,
        deadline,
        policy: fitted,
        process_id,
    };
    let mut process = start_captured_process(child, &context, observer, &mut kill)?;
    let origin_deadline = deadline_origin(started)
        .checked_add(fitted.timeout())
        .unwrap_or(deadline);
    context.deadline = fitted
        .enclosing_deadline()
        .map_or(origin_deadline, |enclosing| origin_deadline.min(enclosing));
    let status = wait_for_captured_process(&mut process, &context, poll, &mut kill)?;
    let captures = capture_snapshots(&process.readers);
    Ok(Output {
        status,
        stdout: stream_bytes(&captures, "stdout"),
        stderr: stream_bytes(&captures, "stderr"),
    })
}

struct CapturedProcess {
    child: Box<dyn ChildWrapper>,
    readers: Vec<Reader>,
}

fn start_captured_process<Observer, Kill>(
    mut child: Box<dyn ChildWrapper>,
    context: &RunContext,
    observer: Observer,
    kill: &mut Kill,
) -> Result<CapturedProcess>
where
    Observer: FnMut(&[u8]) + Send + 'static,
    Kill: FnMut(&mut dyn ChildWrapper) -> io::Result<()>,
{
    let mut readers = Vec::with_capacity(2);
    if let Err(error) = spawn_readers(
        child.as_mut(),
        &mut readers,
        context.policy.output_limit(),
        observer,
    ) {
        return Err(cleanup::finish_failure(
            error.context(format!("{}: prepare output readers", context.operation)),
            cleanup::CleanupProcess {
                child: &mut child,
                readers: &mut readers,
                kill,
                context,
            },
        ));
    }
    Ok(CapturedProcess { child, readers })
}

fn wait_for_captured_process<Poll, Kill>(
    process: &mut CapturedProcess,
    context: &RunContext,
    poll: Poll,
    kill: &mut Kill,
) -> Result<ExitStatus>
where
    Poll: FnMut(&mut dyn ChildWrapper) -> io::Result<Option<ExitStatus>>,
    Kill: FnMut(&mut dyn ChildWrapper) -> io::Result<()>,
{
    // The work window keeps the operation's own origin, so a readiness-based
    // deadline still grants its full allowance after the child reports ready.
    let work_deadline = context
        .deadline
        .checked_sub(context.policy.cleanup_reservation())
        .unwrap_or(context.started);
    // Readers may drain through the work window and its reserved cleanup, but
    // never outlive the operation's overall deadline.
    for reader in &process.readers {
        reader.set_stop_deadline(Some(context.deadline));
    }
    match wait_for_exit(
        WaitProcess {
            child: process.child.as_mut(),
            readers: &mut process.readers,
            operation: &context.operation,
            deadline: work_deadline,
            timeout: context.policy.work_timeout(),
            status: None,
        },
        poll,
    ) {
        Ok(status) => Ok(status),
        Err(error) => Err(cleanup::finish_failure(
            error,
            cleanup::CleanupProcess {
                child: &mut process.child,
                readers: &mut process.readers,
                kill,
                context,
            },
        )),
    }
}

fn spawn_captured(command: &mut Command, stdin: Option<Stdio>) -> Result<Box<dyn ChildWrapper>> {
    // Transfer the configured command before installing subprocess ownership.
    let mut owned_command = std::mem::replace(command, Command::new(""));
    // A caller-supplied stdin is a deliberate part of the operation, not an
    // oversight: the identifier-artefact build hands its nested Cargo a
    // duplicate of the target lease so the lock outlives an orphaned compiler.
    // Every other caller gets the silent default, because a subprocess that
    // reads an inherited terminal would block the test.
    owned_command.stdin(stdin.unwrap_or_else(Stdio::null));
    owned_command.stdout(Stdio::piped()).stderr(Stdio::piped());
    spawn_owned(owned_command)
}

fn spawn_readers<Observer>(
    child: &mut dyn ChildWrapper,
    readers: &mut Vec<Reader>,
    output_limit: usize,
    observer: Observer,
) -> Result<()>
where
    Observer: FnMut(&[u8]) + Send + 'static,
{
    let stdout = child
        .stdout()
        .take()
        .ok_or_else(|| anyhow!("capture subprocess stdout"))?;
    let stderr = child
        .stderr()
        .take()
        .ok_or_else(|| anyhow!("capture subprocess stderr"))?;
    readers.push(Reader::spawn("stdout", stdout, output_limit, observer)?);
    readers.push(Reader::spawn("stderr", stderr, output_limit, |_| {})?);
    Ok(())
}

pub(crate) fn spawn_owned(command: Command) -> Result<Box<dyn ChildWrapper>> {
    let mut wrapped_command = CommandWrap::from(command);
    let guard = SpawnGuard::new();
    guard.install(&mut wrapped_command);
    #[cfg(any(unix, windows))]
    tree::configure(&mut wrapped_command);
    #[cfg(not(any(unix, windows)))]
    return Err(
        io::Error::other("process-tree supervision is unsupported on this platform").into(),
    );
    #[cfg(any(unix, windows))]
    finish_wrapped_spawn(&mut wrapped_command, &guard)
}

pub(crate) fn finish_wrapped_spawn(
    command: &mut CommandWrap,
    guard: &SpawnGuard,
) -> Result<Box<dyn ChildWrapper>> {
    match command.spawn() {
        Ok(child) => {
            guard.disarm();
            Ok(child)
        }
        Err(spawn_error) if guard.root_child_seen() => {
            let contextual_spawn_error =
                anyhow::Error::new(spawn_error).context("process-tree wrapper setup failed");
            let evidence = guard.kill_error().map_or_else(
                || "root child termination was requested; reaping is unconfirmed".to_owned(),
                |kill_error| {
                    format!("root child termination failed ({kill_error}); reaping is unconfirmed")
                },
            );
            Err(incomplete_cleanup(contextual_spawn_error.context(evidence)))
        }
        Err(unwrapped_spawn_error) => Err(unwrapped_spawn_error.into()),
    }
}
