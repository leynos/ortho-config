//! Bounded, continuously drained stdout and stderr capture for child processes.
//!
//! Two windows are kept per stream. The head is the policy's output limit and is
//! what callers parse and return, so a command's stdout can still be read as
//! JSON. The tail is a fixed, smaller window retained for failure diagnostics.
//! A child that stalls prints nothing while it waits, so the last lines before
//! the stall are the only evidence of what it was waiting for; a diagnostic
//! built from the head alone shows the start of the build and hides exactly the
//! part that explains the timeout.

use super::pipe::{Pipe, ReadProgress};
use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[cfg(test)]
#[path = "capture_property_tests.rs"]
mod property_tests;

const PIPE_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// Bytes retained from the end of each stream for a failure diagnostic.
///
/// This is independent of the policy's output limit, which bounds what callers
/// consume. Its purpose is narrower: when a child stalls, the compile-admission
/// queue lines and rustc heartbeats it last printed say what it was waiting on.
const DIAGNOSTIC_TAIL_BYTES: usize = 64 * 1024;

/// A point-in-time copy of a reader's captured prefix and byte counts.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// Captured bytes, truncated at the reader's configured limit.
    pub bytes: Vec<u8>,
    /// Total number of bytes read, including bytes beyond the capture limit.
    pub bytes_seen: u64,
    /// Whether the stream exceeded the configured capture limit.
    pub truncated: bool,
    /// The last 64 KiB of the stream.
    ///
    /// Public because the documentation runner's failure diagnostic renders it
    /// from another crate; the shared runner itself reports the head only.
    pub tail: Vec<u8>,
}

#[derive(Default)]
pub(super) struct Progress {
    head: Vec<u8>,
    tail: VecDeque<u8>,
    bytes_seen: u64,
    truncated: bool,
}

impl Progress {
    pub(super) fn append(&mut self, bytes: &[u8], limit: usize) {
        self.bytes_seen = self.bytes_seen.saturating_add(bytes.len() as u64);
        let remaining = limit.saturating_sub(self.head.len());
        self.head.extend(bytes.iter().take(remaining).copied());
        self.truncated |= remaining < bytes.len();
        // Copy only the part of the chunk that can survive: anything before
        // the last `DIAGNOSTIC_TAIL_BYTES` of this chunk would be pushed
        // straight back out by the drain below. A large chunk that arrived in
        // one read therefore costs one bounded copy rather than a copy of
        // every byte followed by a drain of almost all of them.
        let first_retained = bytes.len().saturating_sub(DIAGNOSTIC_TAIL_BYTES);
        self.tail.extend(bytes.iter().skip(first_retained).copied());
        let excess = self.tail.len().saturating_sub(DIAGNOSTIC_TAIL_BYTES);
        if excess > 0 {
            self.tail.drain(..excess);
        }
    }

    pub(super) fn snapshot(&self) -> Snapshot {
        Snapshot {
            bytes: self.head.clone(),
            bytes_seen: self.bytes_seen,
            truncated: self.truncated,
            tail: self.tail.iter().copied().collect(),
        }
    }
}

struct DrainState<Observer> {
    pipe: Pipe,
    progress: Arc<Mutex<Progress>>,
    cancellation: Arc<AtomicBool>,
    /// The instant a pending poll must stop waiting and end the reader.
    ///
    /// Shared with [`Reader`] so a runner can tie reader completion to the
    /// operation deadline while the drain thread is parked in a poll wait.
    stop_deadline: Arc<Mutex<Option<Instant>>>,
    /// How long one pending poll parks before draining again.
    ///
    /// Production readers use [`PIPE_POLL_INTERVAL`]; tests lengthen it to
    /// expose a stop-deadline change that failed to wake the parked thread.
    poll_interval: Duration,
    output_limit: usize,
    observer: Observer,
    observer_panicked: bool,
}

impl<Observer> DrainState<Observer>
where
    Observer: FnMut(&[u8]),
{
    fn read_next(&mut self, buffer: &mut [u8]) -> io::Result<Option<ReaderEnd>> {
        let read_progress = self.pipe.read(buffer).map_err(|error| {
            io::Error::new(error.kind(), format!("read subprocess output: {error}"))
        })?;
        match read_progress {
            ReadProgress::Bytes(bytes_read) => {
                self.record_bytes(buffer, bytes_read)?;
                Ok(None)
            }
            ReadProgress::Pending => {
                // Park rather than sleep so a stop request or an earlier stop
                // deadline can wake the drain thread at once instead of
                // waiting for the poll interval. The stop deadline caps the
                // wait, so the reader wakes at its cutoff rather than at the
                // next interval tick.
                let wait = pending_wait(&self.stop_deadline, self.poll_interval);
                thread::park_timeout(wait);
                Ok(None)
            }
            ReadProgress::End => self.finish(ReaderEnd::Eof).map(Some),
        }
    }

    fn record_bytes(&mut self, buffer: &[u8], bytes_read: usize) -> io::Result<()> {
        let bytes = buffer
            .get(..bytes_read)
            .ok_or_else(|| io::Error::other("pipe returned more bytes than the read buffer"))?;
        lock_progress(&self.progress).append(bytes, self.output_limit);
        if !self.observer_panicked {
            let observer_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                (self.observer)(bytes);
            }));
            self.observer_panicked = observer_result.is_err();
        }
        Ok(())
    }

    fn finish(&self, completion: ReaderEnd) -> io::Result<ReaderEnd> {
        if self.observer_panicked {
            Err(io::Error::other("stdout observer panicked"))
        } else {
            Ok(completion)
        }
    }
}

/// Capture and polling limits shared by the reader's spawn entry points.
#[derive(Clone, Copy, Debug)]
struct ReaderLimits {
    /// Maximum bytes retained per stream.
    output_limit: usize,
    /// How long one pending poll parks before checking stop conditions again.
    poll_interval: Duration,
}

/// How long one pending poll parks before checking stop conditions again.
fn pending_wait(stop_deadline: &Mutex<Option<Instant>>, poll_interval: Duration) -> Duration {
    lock_optional(stop_deadline).map_or(poll_interval, |deadline| {
        poll_interval.min(deadline.saturating_duration_since(Instant::now()))
    })
}

/// Whether a stop was requested or the reader's stop deadline has expired.
fn should_stop<Observer>(state: &DrainState<Observer>) -> bool {
    if state.cancellation.load(Ordering::Acquire) {
        return true;
    }
    let stop_deadline = lock_optional(&state.stop_deadline);
    stop_deadline.is_some_and(|deadline| Instant::now() >= deadline)
}

fn drain_pipe<Observer>(mut state: DrainState<Observer>) -> io::Result<ReaderEnd>
where
    Observer: FnMut(&[u8]),
{
    let mut buffer = [0_u8; 8192];
    loop {
        if should_stop(&state) {
            return state.finish(ReaderEnd::Cancelled);
        }
        if let Some(completion) = state.read_next(&mut buffer)? {
            return Ok(completion);
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum ReaderEnd {
    Eof,
    Cancelled,
}

/// Owns a cancellable drain thread and exposes partial capture while it runs.
pub struct Reader {
    stream: &'static str,
    progress: Arc<Mutex<Progress>>,
    cancellation: Arc<AtomicBool>,
    stop_deadline: Arc<Mutex<Option<Instant>>>,
    join: Option<JoinHandle<io::Result<ReaderEnd>>>,
    completion: Option<ReaderEnd>,
    error: Option<String>,
}

impl Reader {
    /// Start a reader that captures up to `output_limit` bytes and optionally
    /// observes every drained chunk.
    ///
    /// # Errors
    ///
    /// Returns an error if the pipe cannot be prepared or the reader thread
    /// cannot be started.
    pub fn spawn<PipeHandle, Observer>(
        stream: &'static str,
        pipe_handle: PipeHandle,
        output_limit: usize,
        observer: Observer,
    ) -> io::Result<Self>
    where
        PipeHandle: super::pipe::Input,
        Observer: FnMut(&[u8]) + Send + 'static,
    {
        let limits = ReaderLimits {
            output_limit,
            poll_interval: PIPE_POLL_INTERVAL,
        };
        Self::spawn_with_limits(stream, pipe_handle, limits, observer)
    }

    /// Start a reader with explicit capture and polling limits.
    ///
    /// Tests use a longer poll interval to prove an earlier stop deadline
    /// wakes the parked thread.
    fn spawn_with_limits<PipeHandle, Observer>(
        stream: &'static str,
        pipe_handle: PipeHandle,
        limits: ReaderLimits,
        observer: Observer,
    ) -> io::Result<Self>
    where
        PipeHandle: super::pipe::Input,
        Observer: FnMut(&[u8]) + Send + 'static,
    {
        let ReaderLimits {
            output_limit,
            poll_interval,
        } = limits;
        #[cfg(unix)]
        let pipe = Pipe::new(pipe_handle)?;
        #[cfg(windows)]
        let pipe = Pipe::new(pipe_handle);
        let progress = Arc::new(Mutex::new(Progress::default()));
        let cancellation = Arc::new(AtomicBool::new(false));
        let stop_deadline = Arc::new(Mutex::new(None));
        let drain_state = DrainState {
            pipe,
            progress: Arc::clone(&progress),
            cancellation: Arc::clone(&cancellation),
            stop_deadline: Arc::clone(&stop_deadline),
            poll_interval,
            output_limit,
            observer,
            observer_panicked: false,
        };
        let join = thread::Builder::new()
            .name(format!("documentation-{stream}-reader"))
            .spawn(move || drain_pipe(drain_state))?;

        Ok(Self {
            stream,
            progress,
            cancellation,
            stop_deadline,
            join: Some(join),
            completion: None,
            error: None,
        })
    }

    /// Collect a finished reader thread without blocking on an active one.
    pub fn refresh(&mut self) {
        let Some(active_join) = self.join.as_ref() else {
            return;
        };
        if !active_join.is_finished() {
            return;
        }
        let Some(completed_join) = self.join.take() else {
            return;
        };
        match completed_join.join() {
            Ok(Ok(completion)) => self.completion = Some(completion),
            Ok(Err(error)) => self.error = Some(format!("{} reader failed: {error}", self.stream)),
            Err(_) => self.error = Some(format!("{} reader thread panicked", self.stream)),
        }
    }

    /// Report whether the reader thread has been joined or detached.
    #[must_use]
    pub const fn is_finished(&self) -> bool {
        self.join.is_none()
    }

    /// Return the stream name used to start this reader.
    #[must_use]
    pub const fn stream(&self) -> &'static str {
        self.stream
    }

    /// Return a read or thread failure captured by the reader.
    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Report whether the reader stopped at a cancellation request.
    #[must_use]
    pub fn was_cancelled(&self) -> bool {
        self.completion == Some(ReaderEnd::Cancelled)
    }

    /// Return the bytes and truncation state captured so far.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        lock_progress(&self.progress).snapshot()
    }

    /// Ask the nonblocking reader to stop at its next poll.
    ///
    /// The drain thread parks between polls, so a stop request unparks it to
    /// make cancellation prompt even when the caller's joining window is short.
    pub fn request_stop(&self) {
        self.cancellation.store(true, Ordering::Release);
        if let Some(join) = self.join.as_ref() {
            join.thread().unpark();
        }
    }

    /// Bound how long the reader may keep polling without finishing.
    ///
    /// The drain thread parks between polls, so every change wakes it. A
    /// deadline that was narrowed to an earlier future instant would otherwise
    /// wait out the previous park before noticing that the cutoff moved; once
    /// woken, the thread re-reads the bound and parks until the earlier of it
    /// and the poll interval. A thread descheduled across the cutoff is not
    /// guaranteed to finish at the instant itself; the runner's bounded join
    /// detaches it and reports unconfirmed reader state rather than claiming
    /// wall-clock completion for a thread the operating system has not run.
    pub fn set_stop_deadline(&self, deadline: Option<Instant>) {
        *lock_optional(&self.stop_deadline) = deadline;
        if let Some(join) = self.join.as_ref() {
            join.thread().unpark();
        }
    }

    /// Join a completed reader without blocking beyond `deadline`.
    pub fn join_until(&mut self, deadline: Instant) {
        while !self.is_finished() && Instant::now() < deadline {
            self.refresh();
            if !self.is_finished() {
                thread::sleep(
                    PIPE_POLL_INTERVAL.min(deadline.saturating_duration_since(Instant::now())),
                );
            }
        }
        self.refresh();
    }

    /// Detach an active reader and report whether it was still running.
    pub fn detach_if_running(&mut self) -> bool {
        if self.join.as_ref().is_some_and(JoinHandle::is_finished) {
            self.refresh();
            return false;
        }
        self.join.take().is_some()
    }
}

fn lock_progress(progress: &Mutex<Progress>) -> MutexGuard<'_, Progress> {
    progress
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn lock_optional(deadline: &Mutex<Option<Instant>>) -> MutexGuard<'_, Option<Instant>> {
    deadline
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(all(test, unix))]
#[path = "capture_tests.rs"]
mod tests;
