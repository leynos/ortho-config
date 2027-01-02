//! Poll an owned subprocess while draining its captured output before deadline.

use super::POLL_INTERVAL;
use super::Policy;
use super::capture::Reader;
use anyhow::{Context, Result, anyhow};
use process_wrap::std::ChildWrapper;
use std::fmt;
use std::io;
use std::process::ExitStatus;
use std::thread;
use std::time::{Duration, Instant};

pub(crate) struct WaitProcess<'a> {
    pub(crate) child: &'a mut dyn ChildWrapper,
    pub(crate) readers: &'a mut [Reader],
    pub(crate) operation: &'a str,
    pub(crate) deadline: Instant,
    pub(crate) timeout: Duration,
    pub(crate) status: Option<ExitStatus>,
}

#[derive(Debug)]
pub(super) struct DeadlineExceeded {
    operation: String,
    reason: &'static str,
    timeout: Option<Duration>,
}

impl DeadlineExceeded {
    /// A running operation that reached its deadline after `timeout`.
    pub(super) fn after(operation: &str, reason: &'static str, timeout: Duration) -> Self {
        Self {
            operation: operation.to_owned(),
            reason,
            timeout: Some(timeout),
        }
    }

    /// An operation refused before starting because its deadline had already
    /// passed, so there is no elapsed timeout to report.
    pub(super) fn before_start(operation: &str, reason: &'static str) -> Self {
        Self {
            operation: operation.to_owned(),
            reason,
            timeout: None,
        }
    }
}

impl fmt::Display for DeadlineExceeded {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.timeout {
            Some(timeout) => write!(
                formatter,
                "{}: {} after {}ms",
                self.operation,
                self.reason,
                timeout.as_millis()
            ),
            None => write!(formatter, "{}: {}", self.operation, self.reason),
        }
    }
}

impl std::error::Error for DeadlineExceeded {}

/// Build the typed refusal for an operation with no time left to start.
pub(super) fn refused_start(policy: Policy, operation: &str) -> anyhow::Error {
    let reason = if policy.enclosing_deadline().is_some() {
        "could not start before its enclosing deadline"
    } else {
        "could not start before its operation deadline"
    };
    DeadlineExceeded::before_start(operation, reason).into()
}

/// Fit an operation policy to its enclosing deadline at the instant it starts.
///
/// Returns the fitted policy and the operation deadline derived from it, or
/// the typed refusal when the enclosing deadline leaves no time to spawn.
pub(super) fn fit_start(
    policy: Policy,
    started: Instant,
    operation: &str,
) -> Result<(Policy, Instant)> {
    let fitted = policy
        .fitted_to(started)
        .ok_or_else(|| refused_start(policy, operation))?;
    let deadline = started
        .checked_add(fitted.timeout())
        .ok_or_else(|| anyhow!("{operation}: operation deadline is out of range"))?;
    if deadline <= started {
        return Err(refused_start(policy, operation));
    }
    Ok((fitted, deadline))
}

pub(crate) fn wait_for_exit<Poll>(
    mut process: WaitProcess<'_>,
    mut poll: Poll,
) -> Result<ExitStatus>
where
    Poll: FnMut(&mut dyn ChildWrapper) -> io::Result<Option<ExitStatus>>,
{
    loop {
        refresh_output_readers(&mut process)?;
        ensure_before_deadline(&process)?;
        poll_running_process(&mut process, &mut poll)?;
        ensure_before_deadline(&process)?;
        if let Some(status) = completed_process_status(&process) {
            return Ok(status);
        }
        sleep_until_next_poll(&process);
    }
}

fn refresh_output_readers(process: &mut WaitProcess<'_>) -> Result<()> {
    for reader in process.readers.iter_mut() {
        reader.refresh();
    }
    if let Some(reader_error) = process.readers.iter().find_map(|reader| reader.error()) {
        Err(anyhow!("{}: {reader_error}", process.operation))
    } else {
        Ok(())
    }
}

fn ensure_before_deadline(process: &WaitProcess<'_>) -> Result<()> {
    if Instant::now() >= process.deadline {
        Err(expired_operation_error(process))
    } else {
        Ok(())
    }
}

fn poll_running_process<Poll>(process: &mut WaitProcess<'_>, poll: &mut Poll) -> Result<()>
where
    Poll: FnMut(&mut dyn ChildWrapper) -> io::Result<Option<ExitStatus>>,
{
    if process.status.is_none() {
        // A tree-completion writer scan runs inside the poll, so it must share
        // the work deadline rather than use a fresh allowance of its own.
        super::tree::set_writer_scan_deadline(process.child, process.deadline);
        process.status = poll(process.child)
            .with_context(|| format!("{}: wait for subprocess", process.operation))?;
    }
    Ok(())
}

fn completed_process_status(process: &WaitProcess<'_>) -> Option<ExitStatus> {
    process
        .status
        .filter(|_| process.readers.iter().all(Reader::is_finished))
}

fn sleep_until_next_poll(process: &WaitProcess<'_>) {
    thread::sleep(POLL_INTERVAL.min(process.deadline.saturating_duration_since(Instant::now())));
}

fn expired_operation_error(process: &WaitProcess<'_>) -> anyhow::Error {
    let reason = match (
        process.status.is_some(),
        process.readers.iter().all(Reader::is_finished),
    ) {
        (true, true) => "subprocess completed after operation deadline",
        (true, false) => "captured output remained open",
        (false, _) => "subprocess timed out",
    };
    DeadlineExceeded::after(process.operation, reason, process.timeout).into()
}
