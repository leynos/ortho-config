//! Check the reader's observer-failure and detach branches.
//!
//! A drain thread normally ends by observing end-of-file. The two ways it does
//! not are worth forcing: an observer that panics must fail the reader rather
//! than kill the thread silently, and a reader still running when cleanup
//! expires must be detachable so the runner can report it instead of blocking
//! forever. Both are only reachable with a real pipe, so the probes spawn one.

use super::{Reader, ReaderLimits};

use std::process::{Child, ChildStdout, Command, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// A deadline generous enough for a local probe to drain.
const JOIN_BUDGET: Duration = Duration::from_secs(5);

/// Test-only observation of the drain thread without joining it.
///
/// The runner's cleanup snapshots unfinished readers before it refreshes or
/// joins them, so a regression needs a reader whose thread has ended while
/// the `Reader` itself is still unjoined. No public method exposes that state,
/// because production code never needs it.
impl Reader {
    /// Report whether the drain thread has ended, leaving it unjoined.
    #[must_use]
    pub(crate) fn thread_finished(&self) -> bool {
        self.join.as_ref().is_some_and(JoinHandle::is_finished)
    }
}

/// Spawn a probe whose stdout is piped, returning the child and that stream.
///
/// The spawn cannot be asserted here: `expect` in a test helper outside a
/// `#[test]` function is denied, so the failure travels back to the case.
fn probe(script: &str) -> std::io::Result<(Child, ChildStdout)> {
    let mut child = Command::new("sh")
        .args(["-c", script])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| std::io::Error::other("the probe stdout is not piped"))?;
    Ok((child, stdout))
}

#[cfg_attr(
    ortho_config_dev_fast,
    ignore = "Cranelift cannot unwind on a spawned thread; LLVM coverage runs this test"
)]
#[test]
fn a_panicking_observer_fails_the_reader() {
    let (mut child, stdout) = probe("printf 'hello'").expect("the probe starts");
    let mut reader = Reader::spawn("stdout", stdout, 1024, |_| panic!("observer exploded"))
        .expect("the reader starts over the probe pipe");

    reader.join_until(Instant::now() + JOIN_BUDGET);

    assert!(reader.is_finished(), "the reader reaches end-of-file");
    let error = reader
        .error()
        .expect("a panicking observer is reported, not swallowed");
    assert!(
        error.contains("stdout observer panicked"),
        "the failure names the observer: {error}"
    );
    child.wait().expect("the probe exits");
}

#[test]
fn a_running_reader_is_detached_and_reports_unfinished() {
    let (mut child, stdout) = probe("sleep 5").expect("the probe starts");
    let mut reader =
        Reader::spawn("stdout", stdout, 1024, |_| {}).expect("the reader starts over the pipe");

    assert!(!reader.is_finished(), "the probe still holds the pipe");
    assert!(
        reader.detach_if_running(),
        "a running reader is reported as detached"
    );
    assert!(
        reader.is_finished(),
        "a detached reader is no longer joinable"
    );
    assert!(
        reader.snapshot().bytes.is_empty(),
        "nothing was written before the detach"
    );

    child.kill().expect("the probe is still running");
    child.wait().expect("the probe is reaped");
}

#[test]
fn a_finished_reader_is_not_detached() {
    let (mut child, stdout) = probe("printf 'done'").expect("the probe starts");
    let mut reader = Reader::spawn("stdout", stdout, 1024, |_| {}).expect("the reader starts");
    child.wait().expect("the probe exits");
    reader.join_until(Instant::now() + JOIN_BUDGET);

    assert!(
        !reader.detach_if_running(),
        "a reader that already reached end-of-file has nothing to detach"
    );
    assert_eq!(reader.snapshot().bytes, b"done");
}

#[test]
fn captured_bytes_keep_the_whole_stream_when_it_fits() {
    let (mut child, stdout) = probe("printf 'abcdefghij'").expect("the probe starts");
    let mut reader = Reader::spawn("stdout", stdout, 1024, |_| {}).expect("the reader starts");
    child.wait().expect("the probe exits");
    reader.join_until(Instant::now() + JOIN_BUDGET);

    let snapshot = reader.snapshot();

    assert_eq!(snapshot.bytes, b"abcdefghij");
    assert_eq!(snapshot.bytes_seen, 10);
    assert!(!snapshot.truncated);
    assert_eq!(snapshot.tail, b"abcdefghij");
}

#[test]
fn a_stalled_writer_can_be_told_to_stop() {
    let (mut child, stdout) = probe("printf 'x'; sleep 5").expect("the probe starts");
    let mut reader = Reader::spawn("stdout", stdout, 1024, |_| {}).expect("the reader starts");
    reader.request_stop();
    reader.join_until(Instant::now() + JOIN_BUDGET);

    assert!(reader.is_finished(), "the reader honours the stop request");
    assert!(
        reader.was_cancelled(),
        "the reader reports that it stopped before end-of-file"
    );

    child.kill().expect("the probe is still running");
    child.wait().expect("the probe is reaped");
}

#[test]
fn an_expired_stop_deadline_cancels_the_reader_within_a_bounded_join() {
    let (mut child, stdout) = probe("printf 'x'; sleep 5").expect("the probe starts");
    let mut reader = Reader::spawn("stdout", stdout, 1024, |_| {}).expect("the reader starts");
    reader.set_stop_deadline(Some(Instant::now()));
    let started = Instant::now();
    reader.join_until(started + Duration::from_millis(150));

    assert!(
        reader.is_finished(),
        "an expired stop deadline ends the reader before the join bound"
    );
    assert!(
        reader.was_cancelled(),
        "cancellation by deadline reports before end-of-file"
    );
    assert!(
        started.elapsed() < Duration::from_millis(150),
        "the bounded join waited the full window: {:?}",
        started.elapsed()
    );

    child.kill().expect("the probe is still running");
    child.wait().expect("the probe is reaped");
}

#[test]
fn an_unexpired_stop_deadline_leaves_the_reader_draining() {
    let (mut child, stdout) = probe("printf 'x'; sleep 5").expect("the probe starts");
    let mut reader = Reader::spawn("stdout", stdout, 1024, |_| {}).expect("the reader starts");
    reader.set_stop_deadline(Some(Instant::now() + Duration::from_secs(1)));
    reader.join_until(Instant::now() + Duration::from_millis(60));

    assert!(
        !reader.is_finished(),
        "a reader with a future deadline keeps draining an open pipe"
    );
    assert!(
        !reader.was_cancelled(),
        "a reader with a future deadline has not reported cancellation"
    );

    child.kill().expect("the probe is still running");
    child.wait().expect("the probe is reaped");
}

/// Narrowing a future deadline must wake the parked drain thread.
///
/// The reader parks for ten seconds between polls, so a thread that was only
/// woken by an already-expired deadline would sleep past the new 150 ms cutoff
/// and still be draining when the join bound expires. Completion at the
/// cutoff proves the deadline change itself wakes the thread and re-arms its
/// park for the earlier instant.
#[test]
fn narrowing_the_stop_deadline_wakes_a_parked_reader_until_its_cutoff() {
    let (mut child, stdout) = probe("printf 'x'; sleep 5").expect("the probe starts");
    let mut reader = Reader::spawn_with_limits(
        "stdout",
        stdout,
        ReaderLimits {
            output_limit: 1024,
            poll_interval: Duration::from_secs(30),
        },
        |_| {},
    )
    .expect("the reader starts over the probe pipe");
    std::thread::sleep(Duration::from_millis(50));
    let cutoff = Instant::now() + Duration::from_millis(150);
    reader.set_stop_deadline(Some(cutoff));
    reader.join_until(cutoff + Duration::from_secs(2));

    assert!(
        reader.is_finished(),
        "the narrowed deadline did not wake the parked reader"
    );
    assert!(
        reader.was_cancelled(),
        "cancellation at the narrowed deadline reports before end-of-file"
    );
    assert!(
        Instant::now() >= cutoff,
        "the reader stopped before its narrowed deadline"
    );
    assert!(
        Instant::now() < cutoff + Duration::from_secs(2),
        "the reader did not finish at its narrowed cutoff: {:?} after",
        Instant::now().saturating_duration_since(cutoff)
    );

    child.kill().expect("the probe is still running");
    child.wait().expect("the probe is reaped");
}

#[test]
fn a_finished_unjoined_reader_is_still_unfinished_until_refreshed() {
    let (mut child, stdout) = probe(":").expect("the probe starts");
    let mut reader = Reader::spawn("stdout", stdout, 1024, |_| {}).expect("the reader starts");
    let deadline = Instant::now() + JOIN_BUDGET;
    while !reader.thread_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        reader.thread_finished(),
        "the probe's stream reached end-of-file"
    );
    assert!(
        !reader.is_finished(),
        "an ended thread stays unjoined until a refresh collects it"
    );
    reader.refresh();
    assert!(reader.is_finished(), "the refresh joins the ended reader");

    child.wait().expect("the probe exits");
}
