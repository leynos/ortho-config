//! The supervised probe guard shared by the Unix teardown regressions.
//!
//! The guard owns the spawned probe, its nested writer, and the cleanup that
//! must run even when an assertion fails. It lives apart from the individual
//! regressions so they read as a sequence of observed facts.

use super::{
    BUDGET, ChildWrapper, Pid, Signal, Supervisor, killpg, read_marked_pid, spawn_supervised,
};
use std::process::Child;

/// Kill a recorded nested group even when an assertion fails first.
pub(super) struct WriterGuard {
    /// The nested group leader's PID.
    process_id: u32,
    /// Whether the guard still owns the lifetime of the group.
    armed: bool,
}

impl WriterGuard {
    /// Guard the nested writer reported by the probe.
    pub(super) const fn new(process_id: u32) -> Self {
        Self {
            process_id,
            armed: true,
        }
    }

    /// Stop guarding after teardown has already removed the group.
    pub(super) const fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for WriterGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        if let Ok(raw) = i32::try_from(self.process_id) {
            let _kill_result = killpg(Pid::from_raw(raw), Signal::SIGKILL);
        }
    }
}

/// Kill and reap a process used as an unrelated sentinel.
pub(super) struct Sentinel(pub(super) Child);

impl Drop for Sentinel {
    fn drop(&mut self) {
        let _kill_result = self.0.kill();
        let _wait_result = self.0.wait();
    }
}

/// The supervised probe and its armed writer guard.
pub(super) struct SupervisedProbe {
    /// The probe root and its tree wrapper.
    pub(super) child: Box<dyn ChildWrapper>,
    /// The handle that terminates the probe's whole tree.
    pub(super) supervisor: Supervisor,
    /// The probe root's PID.
    pub(super) root: u32,
    /// The nested writer's PID.
    pub(super) writer: u32,
    /// Kills the nested writer's group if a test fails.
    pub(super) guard: WriterGuard,
}

/// Read a probe's marked PID, tearing the tree down before unwinding on failure.
///
/// A failed PID wait leaves the probe root and its nested group running. The
/// wrapper's own drop kills only the root group, so this tears the whole tree
/// down with the supervisor and reports a failed teardown alongside the wait
/// error rather than hiding a leaked tree behind the missing output.
pub(super) fn require_marked_pid(
    child: &mut dyn ChildWrapper,
    supervisor: &Supervisor,
    marker: &str,
) -> u32 {
    match read_marked_pid(child, marker) {
        Ok(pid) => pid,
        Err(error) => {
            let teardown = supervisor.terminate(child, BUDGET);
            match teardown {
                Ok(_report) => panic!("the probe should report {marker}: {error}"),
                Err(teardown_error) => panic!(
                    concat!(
                        "the probe should report {marker}: {error}; ",
                        "the fallback teardown also failed: {teardown_error}",
                    ),
                    marker = marker,
                    error = error,
                    teardown_error = teardown_error,
                ),
            }
        }
    }
}

/// Spawn the probe and take its writer under an armed guard.
///
/// A `supervised_probe` failure tears down the probe's tree before the test
/// fixture can use it, so an unwinding spawn does not leave a nested group
/// behind.
pub(super) fn spawn_supervised_probe() -> SupervisedProbe {
    let (mut child, supervisor) = spawn_supervised().expect("the supervised probe should start");
    let root = child.id();
    let writer = require_marked_pid(child.as_mut(), &supervisor, super::WRITER_PID_MARKER);
    let guard = WriterGuard::new(writer);
    SupervisedProbe {
        child,
        supervisor,
        root,
        writer,
        guard,
    }
}

/// The `rstest` fixture providing a freshly spawned supervised probe.
#[rstest::fixture]
pub(super) fn supervised_probe() -> SupervisedProbe {
    spawn_supervised_probe()
}
