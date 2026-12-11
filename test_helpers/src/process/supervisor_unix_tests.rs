//! Live regressions for supervisor-tree teardown on Unix.
//!
//! Each case starts this test binary again as an ignored probe, which starts a
//! `sleep` in its own process group with `process_group(0)` and reports its
//! PID. That is the shape the runner gives a nested Cargo build, without
//! relying on shell job control, which a non-interactive `sh` may leave off.
//! Teardown must reach the nested group without touching an unrelated process,
//! and the wrapper's own single-group kill must remain independent of it.

use super::super::{configure, configure_session};
use super::Supervisor;
use super::scan::ProcessId;
use nix::sys::signal::{Signal, kill, killpg};
use nix::unistd::{Pid, getpgid};
use process_wrap::std::{ChildWrapper, CommandWrap};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

#[path = "supervisor_unix_liveness.rs"]
mod liveness;

use self::liveness::{process_is_active, wait_for_status, wait_until_inactive, wait_until_stopped};

/// The bound every case allows a teardown or a liveness wait.
const BUDGET: Duration = Duration::from_secs(5);

/// The qualified name of the ignored probe this suite drives.
const NESTED_WRITER_PROBE: &str = "process::tree::supervisor::tests::nested_writer_probe";

/// The qualified name of the ignored orphaned-writer probe.
const ORPHANED_WRITER_PROBE: &str = "process::tree::supervisor::tests::orphaned_writer_probe";

/// The marker the probe prints before the nested writer's PID.
const WRITER_PID_MARKER: &str = "LEASE_NESTED_WRITER_PID=";

/// The marker the orphaned-writer probe prints before the orphan's PID.
const ORPHAN_PID_MARKER: &str = "LEASE_ORPHANED_WRITER_PID=";

/// The qualified name of the ignored zombie-leader probe.
#[cfg(target_os = "linux")]
const ZOMBIE_LEADER_PROBE: &str = "process::tree::supervisor::tests::zombie_leader_probe";

/// The marker the zombie-leader probe prints before the worker PID.
#[cfg(target_os = "linux")]
const ZOMBIE_LEADER_MARKER: &str = "LEASE_ZOMBIE_LEADER_PID=";

/// Start `sleep` in a process group of its own and report its PID.
///
/// Ignored so an ordinary run never starts it; the regressions below select it
/// by exact name when they re-run this binary as their own child.
#[test]
#[ignore = "executed as a supervised root by the supervisor-teardown regressions"]
fn nested_writer_probe() {
    let child = Command::new("sleep")
        .arg("60")
        .process_group(0)
        .spawn()
        .expect("the nested writer should start");
    let standard_output = std::io::stdout();
    let mut output = standard_output.lock();
    writeln!(output, "{WRITER_PID_MARKER}{}", child.id()).expect("report the nested writer PID");
    output.flush().expect("flush the nested writer PID");
    // Dropping the handle neither kills nor reaps the writer; the supervisor
    // tree owns both lifetimes.
    drop(child);
    std::thread::sleep(Duration::from_secs(60));
}

/// Start a writer whose own parent exits, orphaning it into the session.
///
/// Ignored so an ordinary run never starts it; the orphan regression selects
/// it by exact name. The shell leads a new process group in the probe's
/// session; its background `sleep` inherits that group, and the shell exits
/// immediately. The writer is therefore no longer a descendant of the probe
/// when the test starts teardown, but it is still in the probe's session.
#[test]
#[ignore = "executed as a session-scan root by the orphan regression"]
fn orphaned_writer_probe() {
    let mut shell = Command::new("sh")
        .args(["-c", "sleep 60 & echo LEASE_ORPHANED_WRITER_PID=$!; exit 0"])
        .process_group(0)
        .spawn()
        .expect("the intermediate process should start");
    let _status = shell.wait().expect("the intermediate process should exit");
    std::thread::sleep(Duration::from_secs(60));
}

/// Start a process whose thread-group leader exits while a worker sleeps.
///
/// Ignored so an ordinary run never starts it; the zombie-leader regression
/// selects it by exact name. `pthread_exit` on the Python main thread leaves
/// the leader as a zombie while the sleeping worker keeps the group live.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "executed as a supervised root by the zombie-leader regression"]
fn zombie_leader_probe() {
    let script = concat!(
        "import ctypes, threading, time\n",
        "threading.Thread(target=time.sleep, args=(60,)).start()\n",
        "ctypes.CDLL(None).pthread_exit(None)\n",
    );
    let child = Command::new("python3")
        .args(["-c", script])
        .process_group(0)
        .spawn()
        .expect("the python worker should start");
    let standard_output = std::io::stdout();
    let mut output = standard_output.lock();
    writeln!(output, "{ZOMBIE_LEADER_MARKER}{}", child.id())
        .expect("the zombie leader PID should be reported");
    output
        .flush()
        .expect("the zombie leader PID should reach the parent");
    drop(child);
    std::thread::sleep(Duration::from_secs(60));
}

/// Spawn `probe` under the selected Unix tree owner.
fn spawn_probe(
    probe: &str,
    configure_tree: fn(&mut CommandWrap) -> Supervisor,
) -> std::io::Result<(Box<dyn ChildWrapper>, Supervisor)> {
    let executable = std::env::current_exe()?;
    let mut command = Command::new(executable);
    command
        .args([
            "--ignored",
            "--exact",
            "--quiet",
            "--nocapture",
            "--test-threads=1",
            probe,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut wrapped = CommandWrap::from(command);
    let supervisor = configure_tree(&mut wrapped);
    let child = wrapped.spawn()?;
    Ok((child, supervisor))
}

/// Spawn the nested-writer probe under the group-only owner.
fn spawn_supervised() -> std::io::Result<(Box<dyn ChildWrapper>, Supervisor)> {
    spawn_probe(NESTED_WRITER_PROBE, configure)
}

/// Spawn the orphaned-writer probe under the session-isolating owner.
fn spawn_isolated() -> std::io::Result<(Box<dyn ChildWrapper>, Supervisor)> {
    spawn_probe(ORPHANED_WRITER_PROBE, configure_session)
}

/// Read the nested writer's PID from the probe's marked output line.
fn read_writer_pid(child: &mut dyn ChildWrapper) -> std::io::Result<u32> {
    read_marked_pid(child, WRITER_PID_MARKER)
}

/// Read the orphaned writer's PID from the probe's marked output line.
fn read_orphan_pid(child: &mut dyn ChildWrapper) -> std::io::Result<u32> {
    read_marked_pid(child, ORPHAN_PID_MARKER)
}

/// Read a PID after `marker` from the probe's output.
///
/// The test harness writes its own header lines, so the reader skips until the
/// marker rather than assuming the first line carries the PID. A reader thread
/// keeps the blocking pipe read off the caller, and the caller's bound still
/// applies: `supervised_probe` tears the tree down before unwinding when this
/// wait expires.
fn read_marked_pid(child: &mut dyn ChildWrapper, marker: &str) -> std::io::Result<u32> {
    let stdout = child
        .stdout()
        .take()
        .ok_or_else(|| std::io::Error::other("the supervised probe has no captured stdout"))?;
    let timeout_message = format!("the supervised probe did not report {marker} within {BUDGET:?}");
    let marker_owned = marker.to_owned();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let _send_result = sender.send(read_pid_line(&mut reader, &marker_owned));
    });
    match receiver.recv_timeout(BUDGET) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            timeout_message,
        )),
        Err(RecvTimeoutError::Disconnected) => Err(std::io::Error::other(
            "the probe output reader stopped before reporting its PID",
        )),
    }
}

/// Read one marked PID line from `reader`.
fn read_pid_line(reader: &mut impl BufRead, marker: &str) -> std::io::Result<u32> {
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            return Err(std::io::Error::other(
                "the supervised probe exited before reporting its writer PID",
            ));
        }
        if let Some(raw) = line.trim().strip_prefix(marker) {
            return raw
                .parse()
                .map_err(|_| std::io::Error::other("the probe reported a non-numeric PID"));
        }
    }
}

/// Whether `process_id` leads the process group it names.
fn writer_leads_its_own_group(process_id: u32) -> std::io::Result<bool> {
    let raw = i32::try_from(process_id)
        .map_err(|_| std::io::Error::other("invalid writer process ID"))?;
    let pid = Pid::from_raw(raw);
    Ok(getpgid(Some(pid))? == pid)
}

/// The process group `process_id` belongs to.
fn process_group_of(process_id: u32) -> std::io::Result<u32> {
    let raw = i32::try_from(process_id)
        .map_err(|_| std::io::Error::other("invalid writer process ID"))?;
    let group = getpgid(Some(Pid::from_raw(raw)))?;
    u32::try_from(group.as_raw())
        .map_err(|_| std::io::Error::other("process group exceeds the reported range"))
}

#[path = "supervisor_unix_probe.rs"]
mod probe;

use probe::{Sentinel, WriterGuard, supervised_probe};

#[test]
fn teardown_kills_a_nested_process_group() {
    let mut probe = supervised_probe();
    assert!(
        writer_leads_its_own_group(probe.writer).expect("the writer's group should be observable"),
        "the nested writer should lead the group it names",
    );
    assert!(
        process_is_active(ProcessId::new(probe.writer), Instant::now() + BUDGET)
            .expect("the nested writer should be observable"),
        "the nested writer should be running before teardown",
    );

    let report = probe
        .supervisor
        .terminate(probe.child.as_mut(), BUDGET)
        .expect("teardown should confirm the whole tree");

    assert!(
        report.survivors().is_empty(),
        "a confirmed teardown reports no survivors: {report}",
    );
    assert!(
        report.signalled_groups().len() >= 2,
        "teardown signals the nested group and the supervisor group: {report}",
    );
    assert_eq!(
        report.signalled_groups().last(),
        Some(&probe.root),
        "the supervisor group is signalled last: {report}",
    );
    wait_until_inactive(ProcessId::new(probe.writer), BUDGET)
        .expect("the nested writer should be gone");
    wait_until_inactive(ProcessId::new(probe.root), BUDGET).expect("the supervisor should be gone");
    probe.guard.disarm();
}

#[test]
fn teardown_kills_a_stopped_nested_writer() {
    let mut probe = supervised_probe();
    let raw = i32::try_from(probe.writer).expect("the writer PID fits a Unix process ID");
    kill(Pid::from_raw(raw), Signal::SIGSTOP).expect("the nested writer should stop");
    wait_until_stopped(ProcessId::new(probe.writer), BUDGET)
        .expect("the nested writer should stop before teardown");

    let report = probe
        .supervisor
        .terminate(probe.child.as_mut(), BUDGET)
        .expect("a stopped nested group is still killable");

    assert!(
        report.survivors().is_empty(),
        "a stopped group still dies to SIGKILL: {report}",
    );
    wait_until_inactive(ProcessId::new(probe.writer), BUDGET)
        .expect("the stopped writer should be gone");
    probe.guard.disarm();
}

#[test]
fn teardown_leaves_an_unrelated_process_running() {
    let sentinel = Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("the unrelated sentinel should start");
    let sentinel_guard = Sentinel(sentinel);
    let sentinel_id = sentinel_guard.0.id();
    let mut probe = supervised_probe();

    let _report = probe
        .supervisor
        .terminate(probe.child.as_mut(), BUDGET)
        .expect("teardown should confirm the whole tree");

    assert!(
        process_is_active(ProcessId::new(sentinel_id), Instant::now() + BUDGET)
            .expect("the sentinel should be observable"),
        "teardown must not signal a process outside the supervised tree",
    );
    wait_until_inactive(ProcessId::new(probe.writer), BUDGET)
        .expect("the nested writer should be gone");
    probe.guard.disarm();
}

#[test]
fn teardown_reaches_a_writer_orphaned_before_enumeration() {
    let (mut child, supervisor) = spawn_isolated().expect("the isolated probe should start");
    let root = child.id();
    let orphan = read_orphan_pid(child.as_mut()).expect("the probe should report its orphan");
    let orphan_group =
        process_group_of(orphan).expect("the orphan's process group should be observable");
    let mut guard = WriterGuard::new(orphan_group);
    // The shell that led the orphan's group exits immediately after printing
    // the PID; wait for that, so the writer is no longer reachable through
    // parent links from the probe when teardown starts.
    wait_until_inactive(ProcessId::new(orphan_group), BUDGET)
        .expect("the intermediate group leader should exit");
    assert!(
        process_is_active(ProcessId::new(orphan), Instant::now() + BUDGET)
            .expect("the orphan should be observable"),
        "the orphaned writer should still be running before teardown",
    );

    let report = supervisor
        .terminate(child.as_mut(), BUDGET)
        .expect("session teardown should confirm the whole tree");

    assert!(
        report.survivors().is_empty(),
        "a confirmed teardown reports no survivors: {report}",
    );
    assert!(
        report.signalled_groups().contains(&orphan_group),
        "teardown signals the orphan's group even though its leader exited: {report}",
    );
    wait_until_inactive(ProcessId::new(orphan), BUDGET)
        .expect("the orphaned writer should be gone");
    wait_until_inactive(ProcessId::new(root), BUDGET).expect("the supervisor should be gone");
    guard.disarm();
}

#[test]
fn a_per_tree_kill_does_not_reach_a_nested_group() {
    let mut probe = supervised_probe();

    probe
        .child
        .start_kill()
        .expect("the wrapper should signal its own group");
    wait_for_status(probe.child.as_mut(), BUDGET)
        .expect("the root should be reaped after its group dies");

    assert!(
        !process_is_active(ProcessId::new(probe.root), Instant::now() + BUDGET)
            .expect("the root should be observable"),
        "the wrapper's kill should remove its own group",
    );
    assert!(
        process_is_active(ProcessId::new(probe.writer), Instant::now() + BUDGET)
            .expect("the nested writer should be observable"),
        "the wrapper's kill cannot reach a nested group; that is why teardown exists",
    );

    let error = probe
        .supervisor
        .terminate(probe.child.as_mut(), BUDGET)
        .expect_err("teardown must refuse a root that was already reaped");
    assert!(
        error.to_string().contains("reaped"),
        "the refusal names the reaped root: {error}",
    );
    let raw = i32::try_from(probe.writer).expect("the writer PID fits a Unix process ID");
    killpg(Pid::from_raw(raw), Signal::SIGKILL).expect("the nested group should be killable");
    wait_until_inactive(ProcessId::new(probe.writer), BUDGET)
        .expect("the nested writer should be gone");
    probe.guard.disarm();
}

#[path = "supervisor_unix_failure_tests.rs"]
mod failure_tests;
