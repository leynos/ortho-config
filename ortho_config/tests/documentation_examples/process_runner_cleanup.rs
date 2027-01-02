//! Bounded cleanup for owned subprocesses and their output readers.

use super::capture::Reader;
use super::diagnostics::{capture_snapshots, format_failure_diagnostic};
use super::{IncompleteCleanup, POLL_INTERVAL, RunContext};
use anyhow::Error;
use process_wrap::std::ChildWrapper;
use std::io;
use std::thread;
use std::time::{Duration, Instant};

pub(super) struct CleanupProcess<'a, Kill> {
    pub(super) child: &'a mut Box<dyn ChildWrapper>,
    pub(super) readers: &'a mut [Reader],
    pub(super) kill: &'a mut Kill,
    pub(super) context: &'a RunContext,
}

#[derive(Default)]
struct CleanupObservation {
    tree_completed: bool,
    wait_error_seen: bool,
    was_incomplete: bool,
    evidence: Vec<String>,
}

impl CleanupObservation {
    /// Record the first failed wait; later failures add nothing new.
    fn record_wait_error(&mut self, wait_error: &io::Error) {
        if self.wait_error_seen {
            return;
        }
        self.wait_error_seen = true;
        self.evidence
            .push(format!("cleanup wait failed: {wait_error}"));
    }
}

/// Cap a cleanup allowance at the operation deadline that still owns it.
pub(crate) fn bounded_cleanup_deadline(
    now: Instant,
    allowance: Duration,
    operation_deadline: Instant,
) -> Instant {
    now.checked_add(allowance)
        .map_or(operation_deadline, |end| end.min(operation_deadline))
}

/// Start cancelling readers late enough to leave them time to reach EOF.
///
/// A short cleanup window spends at most half its remaining time before
/// readers are asked to stop, instead of consuming it all as a fixed offset.
pub(crate) fn reader_stop_deadline(cleanup_deadline: Instant, now: Instant) -> Instant {
    let remaining = cleanup_deadline.saturating_duration_since(now);
    cleanup_deadline
        .checked_sub(Duration::from_millis(50).min(remaining / 2))
        .unwrap_or(now)
}

pub(super) fn finish_failure<Kill>(primary: Error, mut process: CleanupProcess<'_, Kill>) -> Error
where
    Kill: FnMut(&mut dyn ChildWrapper) -> io::Result<()>,
{
    let cleanup_deadline = bounded_cleanup_deadline(
        Instant::now(),
        process.context.policy.cleanup_timeout(),
        process.context.deadline,
    );
    // Readers stop by the cleanup deadline even when the operation deadline
    // has already passed; narrowing to an exhausted window unparks them, so a
    // scheduled reader ends at the cutoff instead of remaining parked past the
    // operation's end. The bounded join below detaches and reports one the
    // scheduler has not run by the cutoff.
    for reader in process.readers.iter() {
        reader.set_stop_deadline(Some(cleanup_deadline));
    }
    let mut observation = CleanupObservation::default();
    record_termination_failure(&mut process, &mut observation);
    // On short budgets leave time for ordinary EOF before cancelling readers.
    let stop_deadline = reader_stop_deadline(cleanup_deadline, Instant::now());
    wait_for_cleanup_completion(&mut process, &mut observation, stop_deadline);
    request_open_readers_to_stop(&mut process);
    wait_for_cleanup_completion(&mut process, &mut observation, cleanup_deadline);
    record_unfinished_process_tree(&mut observation);
    collect_reader_outcomes(&mut process, cleanup_deadline, &mut observation);

    let captures = capture_snapshots(process.readers);
    failure_with_evidence(primary, process.context, &captures, &observation)
}

fn record_termination_failure<Kill>(
    process: &mut CleanupProcess<'_, Kill>,
    observation: &mut CleanupObservation,
) where
    Kill: FnMut(&mut dyn ChildWrapper) -> io::Result<()>,
{
    if let Err(kill_error) = (process.kill)(process.child.as_mut())
        && kill_error.kind() != io::ErrorKind::NotFound
    {
        observation.was_incomplete = true;
        observation
            .evidence
            .push(format!("tree termination failed: {kill_error}"));
    }
}

fn wait_for_cleanup_completion<Kill>(
    process: &mut CleanupProcess<'_, Kill>,
    observation: &mut CleanupObservation,
    deadline: Instant,
) where
    Kill: FnMut(&mut dyn ChildWrapper) -> io::Result<()>,
{
    while Instant::now() < deadline {
        observe_cleanup_state(process, observation, deadline);
        if cleanup_is_complete(process, observation) {
            break;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        thread::sleep(POLL_INTERVAL.min(remaining));
    }
}

fn cleanup_is_complete<Kill>(
    process: &CleanupProcess<'_, Kill>,
    observation: &CleanupObservation,
) -> bool
where
    Kill: FnMut(&mut dyn ChildWrapper) -> io::Result<()>,
{
    observation.tree_completed && process.readers.iter().all(Reader::is_finished)
}

fn request_open_readers_to_stop<Kill>(process: &mut CleanupProcess<'_, Kill>)
where
    Kill: FnMut(&mut dyn ChildWrapper) -> io::Result<()>,
{
    for reader in process
        .readers
        .iter()
        .filter(|reader| !reader.is_finished())
    {
        reader.request_stop();
    }
}

fn record_unfinished_process_tree(observation: &mut CleanupObservation) {
    if !observation.tree_completed {
        observation.was_incomplete = true;
        observation
            .evidence
            .push("owned process tree did not complete before the cleanup deadline".to_owned());
    }
}

fn failure_with_evidence(
    primary: Error,
    context: &RunContext,
    captures: &[(&'static str, super::capture::Snapshot)],
    observation: &CleanupObservation,
) -> Error {
    let diagnostic = format_failure_diagnostic(context, captures, &observation.evidence)
        .unwrap_or_else(|_| "subprocess failure diagnostic formatting failed".to_owned());
    let diagnostic_error = primary.context(diagnostic);
    if observation.was_incomplete {
        diagnostic_error.context(IncompleteCleanup)
    } else {
        diagnostic_error
    }
}

fn observe_cleanup_state<Kill>(
    process: &mut CleanupProcess<'_, Kill>,
    observation: &mut CleanupObservation,
    deadline: Instant,
) where
    Kill: FnMut(&mut dyn ChildWrapper) -> io::Result<()>,
{
    // Cleanup owns the remaining time now; a writer scan inherits this
    // deadline instead of a fresh allowance.
    super::tree::set_writer_scan_deadline(process.child.as_mut(), deadline);
    match process.child.try_wait() {
        Ok(Some(_)) => observation.tree_completed = true,
        Ok(None) => {}
        Err(wait_error) => observation.record_wait_error(&wait_error),
    }
    for reader in process.readers.iter_mut() {
        reader.refresh();
    }
}

fn collect_reader_outcomes<Kill>(
    process: &mut CleanupProcess<'_, Kill>,
    cleanup_deadline: Instant,
    observation: &mut CleanupObservation,
) where
    Kill: FnMut(&mut dyn ChildWrapper) -> io::Result<()>,
{
    for reader in process.readers.iter_mut() {
        reader.join_until(cleanup_deadline);
    }
    for reader in process
        .readers
        .iter_mut()
        .filter(|reader| !reader.is_finished())
    {
        if reader.detach_if_running() {
            observation.was_incomplete = true;
            observation.evidence.push(format!(
                "{} reader did not finish before the cleanup deadline",
                reader.stream()
            ));
        }
    }
    for reader in process
        .readers
        .iter()
        .filter(|reader| reader.was_cancelled())
    {
        observation.was_incomplete = true;
        observation.evidence.push(format!(
            "{} reader was cancelled before EOF; writer state is unconfirmed",
            reader.stream()
        ));
    }
    observation.evidence.extend(
        process
            .readers
            .iter()
            .filter_map(|reader| reader.error().map(str::to_owned)),
    );
}
