//! Controlled checks for the contender handoff report.
//!
//! The real regression drives a Cargo build and a waiting contender. These
//! unit cases fix the report field values directly so the checker's accept and
//! reject decisions are exercised without spawning a process.

use super::assert_contender_report;

/// A controlled report keeps a writer alive across the acquisition.
fn live_writer_report() -> String {
    concat!(
        "lease_wait_ms=600\n",
        "writer_alive_before_wait=true\n",
        "heartbeat_before_wait=10\n",
        "writer_alive_before_acquire=true\n",
        "heartbeat_before_acquire=11\n",
        "writer_alive_at_acquire=true\n",
        "heartbeat_at_acquire=12\n",
        "heartbeat_after_window=13\n",
    )
    .to_owned()
}

/// The checker rejects a writer that is still alive at acquisition.
#[test]
fn the_handoff_checker_rejects_a_live_writer_at_acquisition() {
    let error = assert_contender_report(&live_writer_report())
        .expect_err("a writer alive at acquisition must fail the hand-off check");
    assert!(
        error.to_string().contains("still alive at acquisition"),
        "the failure names the acquisition-time liveness: {error:#}",
    );
}

/// The checker accepts a writer that wrote before acquisition and then died.
#[test]
fn the_handoff_checker_accepts_a_writer_that_stopped_before_acquisition() {
    let report = concat!(
        "lease_wait_ms=600\n",
        "writer_alive_before_wait=true\n",
        "heartbeat_before_wait=10\n",
        "writer_alive_before_acquire=true\n",
        "heartbeat_before_acquire=11\n",
        "writer_alive_at_acquire=false\n",
        "heartbeat_at_acquire=12\n",
        "heartbeat_after_window=12\n",
    );
    assert_contender_report(report)
        .expect("a writer that stopped before acquisition is a valid hand-off");
}
