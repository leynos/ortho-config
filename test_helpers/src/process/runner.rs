//! Deadline-bounded subprocess execution shared by workspace tests.

#[path = "runner_cleanup.rs"]
mod cleanup;
#[path = "runner_deadline.rs"]
mod deadline;

use self::cleanup::{
    cleanup_deadline, finish_failure, first_reader_error, reader_cleanup_error, refresh_readers,
    sleep_until, wait_for_readers,
};
use self::deadline::{CommandDeadline, effective_deadline};
use super::{capture, spawn_guard, tree};

use anyhow::{Context, Result, anyhow, bail, ensure};
use process_wrap::std::{ChildWrapper, CommandWrap};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Preserve all command output for callers that report Cargo diagnostics.
const OUTPUT_LIMIT: usize = usize::MAX;

/// Run a subprocess under its own deadline.
///
/// Output is drained concurrently, the root command owns its spawned process
/// tree, and cleanup gets a bounded two-second allowance after timeout or
/// completion. The returned [`Output`] retains both streams.
///
/// # Errors
///
/// Returns an error if the command cannot be spawned, a reader fails, the
/// deadline expires, or process-tree and reader cleanup cannot be confirmed.
pub fn run_with_deadline(
    command: Command,
    command_deadline: Duration,
    description: &str,
) -> Result<Output> {
    run_with_optional_sequence_deadline(command, command_deadline, None, description)
}

/// Run a subprocess under its command deadline and an enclosing sequence
/// deadline.
///
/// The earlier remaining deadline applies, and it is fixed before the child is
/// spawned. Time spent before this function is called, including waiting for a
/// caller-owned lock, is already charged to `sequence_deadline`, and so is the
/// spawn and reader setup inside it.
///
/// # Errors
///
/// Returns an error if the command cannot start before its enclosing deadline,
/// cannot be spawned, a reader fails, or process-tree and reader cleanup cannot
/// be confirmed within the reserved cleanup allowance.
pub fn run_with_deadline_until(
    command: Command,
    command_deadline: Duration,
    sequence_deadline: Instant,
    description: &str,
) -> Result<Output> {
    run_with_optional_sequence_deadline(
        command,
        command_deadline,
        Some(sequence_deadline),
        description,
    )
}

/// Select the effective command budget and run one serialized child process.
fn run_with_optional_sequence_deadline(
    command: Command,
    command_deadline: Duration,
    sequence_deadline: Option<Instant>,
    description: &str,
) -> Result<Output> {
    let deadline = effective_deadline(
        command_deadline,
        sequence_deadline,
        Instant::now(),
        description,
    )
    .ok_or_else(|| anyhow!("{description} deadline is out of range"))?;
    ensure!(
        !deadline.duration.is_zero(),
        "{description} could not start before its enclosing sequence deadline"
    );

    run_command(command, deadline)
}

/// Spawn one owned process tree, capture its streams, and enforce its deadline.
fn run_command(mut command: Command, deadline: CommandDeadline<'_>) -> Result<Output> {
    let description = deadline.description;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = spawn_owned(command).with_context(|| format!("spawn {description}"))?;
    let mut readers = Vec::with_capacity(2);
    if let Err(error) = start_readers(child.as_mut(), &mut readers, description) {
        let primary = error.context(format!("prepare output readers for {description}"));
        return Err(finish_failure(primary, child.as_mut(), &mut readers));
    }

    let status = match wait_for_process(child.as_mut(), &mut readers, deadline) {
        Ok(status) => status,
        Err(error) => return Err(finish_failure(error, child.as_mut(), &mut readers)),
    };

    let reader_deadline = match cleanup_deadline() {
        Ok(cleanup_at) => cleanup_at,
        Err(error) => return Err(finish_failure(error, child.as_mut(), &mut readers)),
    };
    wait_for_readers(&mut readers, reader_deadline);
    if let Some(reader) = readers.iter().find(|reader| reader.was_cancelled()) {
        return Err(anyhow!(
            "{description}: {} output reader was cancelled before EOF",
            reader.stream()
        ));
    }
    if let Some(error) = first_reader_error(&readers) {
        return Err(anyhow!("{description}: {error}"));
    }
    if readers.iter().any(|reader| !reader.is_finished()) {
        return Err(reader_cleanup_error(
            description,
            &mut readers,
            reader_deadline,
        ));
    }

    Ok(Output {
        status,
        stdout: reader_bytes(&readers, "stdout"),
        stderr: reader_bytes(&readers, "stderr"),
    })
}

/// Install shared tree ownership while guarding failures during wrapper setup.
fn spawn_owned(command: Command) -> Result<Box<dyn ChildWrapper>> {
    let mut wrapped_command = CommandWrap::from(command);
    let guard = spawn_guard::SpawnGuard::new();
    guard.install(&mut wrapped_command);
    tree::configure(&mut wrapped_command);
    match wrapped_command.spawn() {
        Ok(child) => {
            guard.disarm();
            Ok(child)
        }
        Err(spawn_error) if guard.root_child_seen() => {
            let evidence = guard.kill_error().map_or_else(
                || "root child termination was requested; reaping is unconfirmed".to_owned(),
                |kill_error| {
                    format!("root child termination failed ({kill_error}); reaping is unconfirmed")
                },
            );
            Err(anyhow!(spawn_error)
                .context("process-tree wrapper setup failed")
                .context(evidence))
        }
        Err(spawn_error) => Err(spawn_error.into()),
    }
}

/// Start one cancellable reader for each captured process stream.
fn start_readers(
    child: &mut dyn ChildWrapper,
    readers: &mut Vec<capture::Reader>,
    description: &str,
) -> Result<()> {
    let stdout = child
        .stdout()
        .take()
        .with_context(|| format!("capture stdout of {description}"))?;
    let stderr = child
        .stderr()
        .take()
        .with_context(|| format!("capture stderr of {description}"))?;
    readers.push(capture::Reader::spawn(
        "stdout",
        stdout,
        OUTPUT_LIMIT,
        |_| {},
    )?);
    readers.push(capture::Reader::spawn(
        "stderr",
        stderr,
        OUTPUT_LIMIT,
        |_| {},
    )?);
    Ok(())
}

/// Poll a process and its readers until the child exits or its deadline expires.
fn wait_for_process(
    child: &mut dyn ChildWrapper,
    readers: &mut [capture::Reader],
    command_deadline: CommandDeadline<'_>,
) -> Result<std::process::ExitStatus> {
    loop {
        refresh_readers(readers);
        if let Some(error) = first_reader_error(readers) {
            return Err(anyhow!("{}: {error}", command_deadline.description));
        }
        if Instant::now() >= command_deadline.at {
            bail!(
                "{} exceeded the {:?} {} deadline",
                command_deadline.description,
                command_deadline.duration,
                command_deadline.scope,
            );
        }
        tree::set_writer_scan_deadline(child, command_deadline.at);
        match child
            .try_wait()
            .with_context(|| format!("wait for {}", command_deadline.description))?
        {
            Some(status) => return Ok(status),
            None => sleep_until(command_deadline.at),
        }
    }
}

/// Copy captured bytes for a named stream, returning empty output when absent.
fn reader_bytes(readers: &[capture::Reader], stream: &str) -> Vec<u8> {
    readers
        .iter()
        .find(|reader| reader.stream() == stream)
        .map(|reader| reader.snapshot().bytes)
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "runner_deadline_tests.rs"]
mod deadline_tests;

#[cfg(all(test, unix))]
#[path = "runner_failure_tests.rs"]
mod failure_tests;

#[cfg(all(test, unix))]
#[path = "runner_guard_tests.rs"]
mod guard_tests;
