//! Windows teardown retry regressions.
//!
//! These cases prove that a retry after the job termination request resumes
//! confirmation rather than suspending an already-exited root again.

use super::{BOUND, spawn_heartbeat_probe};

/// A retry after the job termination request resumes confirmation.
///
/// The root may have exited between the successful `TerminateJobObject` and a
/// failed confirmation. The retry must not suspend that root again; it resumes
/// confirmation and reports the already-empty job.
#[test]
fn a_retry_after_job_termination_resumes_confirmation() {
    let mut probe = spawn_heartbeat_probe();
    let first = probe
        .supervisor
        .terminate(probe.child.as_mut(), BOUND)
        .expect("the first teardown should terminate the job and confirm it");
    assert_eq!(
        first.active_processes(),
        0,
        "the first teardown reports no active processes: {first}",
    );
    let retry = probe
        .supervisor
        .terminate(probe.child.as_mut(), BOUND)
        .expect("a retry after termination must resume confirmation of the exited root");
    assert_eq!(
        retry.active_processes(),
        0,
        "the retry confirms the already-empty job: {retry}",
    );
    drop(probe.child);
    drop(probe.supervisor);
    drop(probe.wrapped);
}
