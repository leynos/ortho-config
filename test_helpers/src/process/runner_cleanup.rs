//! Bounded cleanup for the shared subprocess runner.
//!
//! When an operation fails after its readers started, the runner must
//! terminate the owned process tree, give the readers a bounded window to
//! observe end-of-file, and report every cleanup defect alongside the primary
//! error. The wait loops, cancellation, and reporting live here so `runner.rs`
//! keeps spawning and capture setup and stays inside the file-length cap.

use super::super::{capture, tree};

use anyhow::anyhow;
use process_wrap::std::ChildWrapper;
use std::io;
use std::thread;
use std::time::{Duration, Instant};

/// Interval between nonblocking child and reader polls.
pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// Bounded time reserved to terminate the process tree and drain readers.
const CLEANUP_TIMEOUT: Duration = Duration::from_secs(2);

/// Join reader threads that have already exited.
pub(super) fn refresh_readers(readers: &mut [capture::Reader]) {
    for reader in readers {
        reader.refresh();
    }
}

/// Return the first reader error, if either stream failed.
pub(super) fn first_reader_error(readers: &[capture::Reader]) -> Option<&str> {
    readers.iter().find_map(capture::Reader::error)
}

/// Wait for both readers to observe EOF until the cleanup deadline.
pub(super) fn wait_for_readers(readers: &mut [capture::Reader], deadline: Instant) {
    while readers.iter().any(|reader| !reader.is_finished()) && Instant::now() < deadline {
        refresh_readers(readers);
        if readers.iter().any(|reader| !reader.is_finished()) {
            sleep_until(deadline);
        }
    }
    refresh_readers(readers);
}

/// Terminate the owned tree and stop readers after an operation failure.
pub(super) fn finish_failure(
    primary: anyhow::Error,
    child: &mut dyn ChildWrapper,
    readers: &mut [capture::Reader],
) -> anyhow::Error {
    let deadline = cleanup_deadline().unwrap_or_else(|_| Instant::now());
    let mut cleanup_errors = Vec::new();
    request_tree_termination(child, &mut cleanup_errors);
    let tree_completed = wait_for_tree_and_readers(child, readers, deadline, &mut cleanup_errors);
    if !tree_completed {
        cleanup_errors.push("owned process tree did not finish before the cleanup deadline".into());
    }
    finish_reader_cleanup(readers, deadline, &mut cleanup_errors);
    if cleanup_errors.is_empty() {
        primary
    } else {
        primary.context(format!("cleanup incomplete: {}", cleanup_errors.join("; ")))
    }
}

/// Request termination without masking the operation's original error.
fn request_tree_termination(child: &mut dyn ChildWrapper, errors: &mut Vec<String>) {
    if let Err(error) = child.start_kill()
        && error.kind() != io::ErrorKind::NotFound
    {
        errors.push(format!("process tree termination failed: {error}"));
    }
}

/// Poll the owned tree until it completes or the cleanup budget ends.
///
/// Returns whether the tree completed. Readers are refreshed on each pass so
/// finished ones are collected, but their completion is reported separately:
/// a reader held open by a writer outside the owned tree is not a tree that
/// failed to terminate.
fn wait_for_tree_and_readers(
    child: &mut dyn ChildWrapper,
    readers: &mut [capture::Reader],
    deadline: Instant,
    errors: &mut Vec<String>,
) -> bool {
    let mut tree_completed = false;
    let mut wait_error_seen = false;
    while Instant::now() < deadline {
        refresh_readers(readers);
        tree::set_writer_scan_deadline(child, deadline);
        match child.try_wait() {
            Ok(Some(_)) => tree_completed = true,
            Err(error) if !wait_error_seen => {
                wait_error_seen = true;
                errors.push(format!("process tree wait failed: {error}"));
            }
            Ok(None) | Err(_) => {}
        }
        if tree_completed && readers.iter().all(capture::Reader::is_finished) {
            return true;
        }
        sleep_until(deadline);
    }
    tree_completed
}

/// Cancel readers still running at `deadline`, join within budget, detach any
/// that remain, and return the streams that were unfinished when called.
///
/// The unfinished set is captured before any refresh or join: a reader thread
/// that finished since the caller's last observation is still unjoined here,
/// and collecting it first would drop its stream from the error. Only after
/// the snapshot are the remaining readers asked to stop and joined, so a
/// reader that ends as cancelled rather than detached is still named, and any
/// error it collected during the join can be reported by the caller.
fn stop_unfinished_readers(
    readers: &mut [capture::Reader],
    deadline: Instant,
) -> Vec<&'static str> {
    let unfinished = readers
        .iter()
        .filter(|reader| !reader.is_finished())
        .map(capture::Reader::stream)
        .collect::<Vec<_>>();
    if unfinished.is_empty() {
        return unfinished;
    }
    request_readers_to_stop(readers);
    join_readers_until(readers, deadline);
    for reader in readers.iter_mut().filter(|reader| !reader.is_finished()) {
        reader.detach_if_running();
    }
    unfinished
}

/// Cancel remaining readers, join within budget, and record unfinished work.
///
/// The refresh here collects readers whose threads ended before the cleanup
/// deadline; unlike the success path, there is no separate caller observation
/// whose boundary a refresh would cross.
fn finish_reader_cleanup(
    readers: &mut [capture::Reader],
    deadline: Instant,
    errors: &mut Vec<String>,
) {
    refresh_readers(readers);
    for stream in stop_unfinished_readers(readers, deadline) {
        errors.push(format!(
            "{stream} reader did not finish before the cleanup deadline"
        ));
    }
    if let Some(error) = first_reader_error(readers) {
        errors.push(error.to_owned());
    }
}

/// Request unfinished output readers to stop at their next nonblocking poll.
fn request_readers_to_stop(readers: &[capture::Reader]) {
    for reader in readers.iter().filter(|reader| !reader.is_finished()) {
        reader.request_stop();
    }
}

/// Join each output reader only until the shared cleanup deadline.
fn join_readers_until(readers: &mut [capture::Reader], deadline: Instant) {
    for reader in readers {
        reader.join_until(deadline);
    }
}

/// Describe output readers that did not finish before cleanup expired.
///
/// The unfinished set is captured before any refresh or join, so a reader
/// thread that finished since the caller's last observation is still named.
/// The bounded join then collects any reader error, which is appended to the
/// message rather than dropped.
pub(super) fn reader_cleanup_error(
    description: &str,
    readers: &mut [capture::Reader],
    deadline: Instant,
) -> anyhow::Error {
    let unfinished = stop_unfinished_readers(readers, deadline);
    let mut message = format!(
        "{description}: output readers exceeded their cleanup deadline ({})",
        unfinished.join(", ")
    );
    if let Some(reader_error) = first_reader_error(readers) {
        message.push_str("; ");
        message.push_str(reader_error);
    }
    anyhow!(message)
}

/// Calculate the end of the fixed cleanup allowance.
pub(super) fn cleanup_deadline() -> anyhow::Result<Instant> {
    Instant::now()
        .checked_add(CLEANUP_TIMEOUT)
        .ok_or_else(|| anyhow!("subprocess cleanup deadline is out of range"))
}

/// Sleep no longer than one poll interval or the remaining deadline.
pub(super) fn sleep_until(deadline: Instant) {
    thread::sleep(POLL_INTERVAL.min(deadline.saturating_duration_since(Instant::now())));
}
