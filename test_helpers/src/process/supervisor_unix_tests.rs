//! Live regressions for supervisor-tree teardown on Unix.
//!
//! Each case starts this test binary again as an ignored probe, which starts a
//! `sleep` in its own process group with `process_group(0)` and reports its
//! PID. That is the shape the runner gives a nested Cargo build, without
//! relying on shell job control, which a non-interactive `sh` may leave off.
//! Teardown must reach the nested group without touching an unrelated process,
//! and the wrapper's own single-group kill must remain independent of it.

use super::super::configure;
use super::Supervisor;
#[cfg(not(target_os = "linux"))]
use nix::errno::Errno;
use nix::sys::signal::{Signal, kill, killpg};
use nix::unistd::{Pid, getpgid};
use process_wrap::std::{ChildWrapper, CommandWrap};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The bound every case allows a teardown or a liveness wait.
const BUDGET: Duration = Duration::from_secs(5);

/// The qualified name of the ignored probe this suite drives.
const NESTED_WRITER_PROBE: &str = "process::tree::supervisor::tests::nested_writer_probe";

/// The marker the probe prints before the nested writer's PID.
const WRITER_PID_MARKER: &str = "LEASE_NESTED_WRITER_PID=";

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

/// Spawn the probe under the shared Unix tree owner.
fn spawn_supervised() -> std::io::Result<(Box<dyn ChildWrapper>, Supervisor)> {
    let executable = std::env::current_exe()?;
    let mut command = Command::new(executable);
    command
        .args([
            "--ignored",
            "--exact",
            "--quiet",
            "--nocapture",
            "--test-threads=1",
            NESTED_WRITER_PROBE,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut wrapped = CommandWrap::from(command);
    let supervisor = configure(&mut wrapped);
    let child = wrapped.spawn()?;
    Ok((child, supervisor))
}

/// Read the nested writer's PID from the probe's marked output line.
///
/// The test harness writes its own header lines, so the reader skips until the
/// marker rather than assuming the first line carries the PID.
fn read_writer_pid(child: &mut dyn ChildWrapper) -> std::io::Result<u32> {
    let stdout = child
        .stdout()
        .take()
        .ok_or_else(|| std::io::Error::other("the supervised probe has no captured stdout"))?;
    let mut reader = BufReader::new(stdout);
    loop {
        let mut line = String::new();
        let read = reader.read_line(&mut line)?;
        if read == 0 {
            return Err(std::io::Error::other(
                "the supervised probe exited before reporting its writer PID",
            ));
        }
        if let Some(raw) = line.trim().strip_prefix(WRITER_PID_MARKER) {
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

/// Whether `process_id` is a live, non-zombie process.
fn process_is_active(process_id: u32) -> std::io::Result<bool> {
    #[cfg(target_os = "linux")]
    {
        use cap_std::ambient_authority;
        use cap_std::fs_utf8::Dir;

        let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
        let relative_stat = format!("{process_id}/stat");
        let Some(stat) =
            super::super::read_proc_stat(|| proc_directory.read_to_string(relative_stat.as_str()))?
        else {
            return Ok(false);
        };
        let (state, _, _) = super::super::proc_stat_fields(&stat)?;
        Ok(!matches!(state, 'Z' | 'X'))
    }
    #[cfg(not(target_os = "linux"))]
    {
        active_without_proc(process_id)
    }
}

/// Non-Linux liveness check: signal zero, then read the state for a zombie.
#[cfg(not(target_os = "linux"))]
fn active_without_proc(process_id: u32) -> std::io::Result<bool> {
    let raw = i32::try_from(process_id).map_err(|_| std::io::Error::other("invalid process ID"))?;
    match kill(Pid::from_raw(raw), None) {
        Ok(()) => Ok(process_state(raw).is_none_or(|state| !matches!(state, 'Z' | 'X'))),
        Err(Errno::ESRCH) => Ok(false),
        Err(error) => Err(std::io::Error::from(error)),
    }
}

/// The first state character reported by `ps`, when the process exists.
#[cfg(not(target_os = "linux"))]
fn process_state(raw: i32) -> Option<char> {
    let output = Command::new("ps")
        .args(["-o", "stat=", "-p"])
        .arg(raw.to_string())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| {
            String::from_utf8_lossy(&output.stdout)
                .trim()
                .chars()
                .next()
        })
        .flatten()
}

/// The first state character from `/proc`, when the process exists.
#[cfg(target_os = "linux")]
fn linux_process_state(process_id: u32) -> std::io::Result<Option<char>> {
    use cap_std::ambient_authority;
    use cap_std::fs_utf8::Dir;

    let proc_directory = Dir::open_ambient_dir("/proc", ambient_authority())?;
    let relative_stat = format!("{process_id}/stat");
    let Some(stat) =
        super::super::read_proc_stat(|| proc_directory.read_to_string(relative_stat.as_str()))?
    else {
        return Ok(None);
    };
    let (state, _, _) = super::super::proc_stat_fields(&stat)?;
    Ok(Some(state))
}

/// Wait until `process_id` is stopped, giving up at `limit`.
fn wait_until_stopped(process_id: u32, limit: Duration) -> std::io::Result<()> {
    let deadline = Instant::now() + limit;
    loop {
        if process_state_of(process_id)? == Some('T') {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("process {process_id} was not stopped before the bound"),
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The state character for `process_id`, when the platform can report it.
fn process_state_of(process_id: u32) -> std::io::Result<Option<char>> {
    #[cfg(target_os = "linux")]
    {
        linux_process_state(process_id)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let raw =
            i32::try_from(process_id).map_err(|_| std::io::Error::other("invalid process ID"))?;
        Ok(process_state(raw))
    }
}

/// Wait until `process_id` is no longer live, giving up at `limit`.
fn wait_until_inactive(process_id: u32, limit: Duration) -> std::io::Result<()> {
    let deadline = Instant::now() + limit;
    while process_is_active(process_id)? {
        if Instant::now() >= deadline {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("process {process_id} was still active after {limit:?}"),
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// Wait until the wrapper can reap `child`, giving up at `limit`.
fn wait_for_status(child: &mut dyn ChildWrapper, limit: Duration) -> std::io::Result<()> {
    let deadline = Instant::now() + limit;
    loop {
        if child.try_wait()?.is_some() {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "the supervised root was not reapable before the bound",
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Kill a recorded nested group even when an assertion fails first.
struct WriterGuard {
    /// The nested group leader's PID.
    process_id: u32,
    /// Whether the guard still owns the lifetime of the group.
    armed: bool,
}

impl WriterGuard {
    /// Guard the nested writer reported by the probe.
    const fn new(process_id: u32) -> Self {
        Self {
            process_id,
            armed: true,
        }
    }

    /// Stop guarding after teardown has already removed the group.
    const fn disarm(&mut self) {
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
struct Sentinel(Child);

impl Drop for Sentinel {
    fn drop(&mut self) {
        let _kill_result = self.0.kill();
        let _wait_result = self.0.wait();
    }
}

#[test]
fn teardown_kills_a_nested_process_group() {
    let (mut child, supervisor) = spawn_supervised().expect("the supervised probe should start");
    let root = child.id();
    let writer = read_writer_pid(child.as_mut()).expect("the probe should report its writer");
    let mut guard = WriterGuard::new(writer);
    assert!(
        writer_leads_its_own_group(writer).expect("the writer's group should be observable"),
        "the nested writer should lead the group it names",
    );
    assert!(
        process_is_active(writer).expect("the nested writer should be observable"),
        "the nested writer should be running before teardown",
    );

    let report = supervisor
        .terminate(child.as_mut(), BUDGET)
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
        Some(&root),
        "the supervisor group is signalled last: {report}",
    );
    wait_until_inactive(writer, BUDGET).expect("the nested writer should be gone");
    wait_until_inactive(root, BUDGET).expect("the supervisor should be gone");
    guard.disarm();
}

#[test]
fn teardown_kills_a_stopped_nested_writer() {
    let (mut child, supervisor) = spawn_supervised().expect("the supervised probe should start");
    let writer = read_writer_pid(child.as_mut()).expect("the probe should report its writer");
    let mut guard = WriterGuard::new(writer);
    let raw = i32::try_from(writer).expect("the writer PID fits a Unix process ID");
    kill(Pid::from_raw(raw), Signal::SIGSTOP).expect("the nested writer should stop");
    wait_until_stopped(writer, BUDGET).expect("the nested writer should stop before teardown");

    let report = supervisor
        .terminate(child.as_mut(), BUDGET)
        .expect("a stopped nested group is still killable");

    assert!(
        report.survivors().is_empty(),
        "a stopped group still dies to SIGKILL: {report}",
    );
    wait_until_inactive(writer, BUDGET).expect("the stopped writer should be gone");
    guard.disarm();
}

#[test]
fn teardown_leaves_an_unrelated_process_running() {
    let sentinel = Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("the unrelated sentinel should start");
    let sentinel_guard = Sentinel(sentinel);
    let sentinel_id = sentinel_guard.0.id();
    let (mut child, supervisor) = spawn_supervised().expect("the supervised probe should start");
    let writer = read_writer_pid(child.as_mut()).expect("the probe should report its writer");
    let mut guard = WriterGuard::new(writer);

    let _report = supervisor
        .terminate(child.as_mut(), BUDGET)
        .expect("teardown should confirm the whole tree");

    assert!(
        process_is_active(sentinel_id).expect("the sentinel should be observable"),
        "teardown must not signal a process outside the supervised tree",
    );
    wait_until_inactive(writer, BUDGET).expect("the nested writer should be gone");
    guard.disarm();
}

#[test]
fn a_per_tree_kill_does_not_reach_a_nested_group() {
    let (mut child, supervisor) = spawn_supervised().expect("the supervised probe should start");
    let root = child.id();
    let writer = read_writer_pid(child.as_mut()).expect("the probe should report its writer");
    let mut guard = WriterGuard::new(writer);

    child
        .start_kill()
        .expect("the wrapper should signal its own group");
    wait_for_status(child.as_mut(), BUDGET)
        .expect("the root should be reaped after its group dies");

    assert!(
        !process_is_active(root).expect("the root should be observable"),
        "the wrapper's kill should remove its own group",
    );
    assert!(
        process_is_active(writer).expect("the nested writer should be observable"),
        "the wrapper's kill cannot reach a nested group; that is why teardown exists",
    );

    let error = supervisor
        .terminate(child.as_mut(), BUDGET)
        .expect_err("teardown must refuse a root that was already reaped");
    assert!(
        error.to_string().contains("reaped"),
        "the refusal names the reaped root: {error}",
    );
    let raw = i32::try_from(writer).expect("the writer PID fits a Unix process ID");
    killpg(Pid::from_raw(raw), Signal::SIGKILL).expect("the nested group should be killable");
    wait_until_inactive(writer, BUDGET).expect("the nested writer should be gone");
    guard.disarm();
}
