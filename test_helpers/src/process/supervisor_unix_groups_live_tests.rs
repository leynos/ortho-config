//! Live-process freeze regressions.
//!
//! These tests spawn real processes to exercise the freeze against a running
//! supervisor group and a forked member that calls `setpgid`.

use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A running member of the supervisor's group is stopped again before the set
/// can be reported stable.
///
/// This is the state left by a member forked during the first `SIGSTOP`: it
/// still runs in the supervisor's group and can call `setpgid` after the
/// nested scan unless the stability check re-freezes it.
#[cfg(unix)]
#[test]
fn a_running_supervisor_group_member_is_refrozen_before_stability() {
    use super::super::scan::{self, GroupId, ProcessId};
    use super::{TreeScan, TreeScope, freeze_descendant_groups};
    use nix::sys::signal::{Signal, killpg};
    use nix::unistd::{Pid, getpgrp};
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};

    /// Kill the test's dedicated group even when an assertion fails.
    struct GroupGuard {
        /// The dedicated process group to kill.
        group: Pid,
        /// The spawned group leader, reaped after the kill.
        child: Option<Child>,
    }

    impl Drop for GroupGuard {
        fn drop(&mut self) {
            let _kill = killpg(self.group, Signal::SIGKILL);
            if let Some(mut child) = self.child.take() {
                let _wait = child.wait();
            }
        }
    }

    let child = Command::new("sleep")
        .arg("60")
        .process_group(0)
        .spawn()
        .expect("the supervised group should start");
    let root = child.id();
    let group = Pid::from_raw(i32::try_from(root).expect("the child PID fits a Unix pid"));
    let _guard = GroupGuard {
        group,
        child: Some(child),
    };
    let caller_group = GroupId::new(getpgrp().as_raw());
    let tree = TreeScan::new(
        ProcessId::new(root),
        TreeScope::Descendants {
            supervisor_group: group,
            caller_group,
        },
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    let frozen = freeze_descendant_groups(&tree, deadline)
        .expect("a running supervisor-group member should be re-frozen and converge");
    assert!(
        frozen.is_empty(),
        "no nested group was observed: {frozen:?}",
    );
    let state = scan::process_state(
        ProcessId::new(root),
        Instant::now() + Duration::from_secs(5),
    )
    .expect("the supervised member should be observable")
    .expect("the supervised member should still exist");
    assert!(
        state.is_stopped(),
        "the supervisor-group member must be stopped before stability: {state:?}",
    );
}

/// A member that forks and calls `setpgid` into a new group is frozen.
///
/// The supervisor group is stopped first, while a child forked before that
/// stop already moved into its own group. The stability scan must see that
/// group, freeze it, and report it stable only after the child stops.
/// The forked-member probe, its guarded groups, and its reported member PID.
#[cfg(target_os = "linux")]
struct ForkedProbe {
    /// Kill both groups and reap the leader on drop.
    guard: GroupGuard,
    /// The spawned leader's PID.
    root: u32,
    /// The leader's own process group.
    group: Pid,
    /// The forked member's PID.
    member: u32,
}

/// Kill both dedicated groups even when an assertion fails.
struct GroupGuard {
    /// The groups to kill.
    groups: [Pid; 2],
    /// The spawned group leader, reaped after the kill.
    child: Option<Child>,
}

impl Drop for GroupGuard {
    fn drop(&mut self) {
        for group in self.groups {
            let _kill = killpg(group, Signal::SIGKILL);
        }
        if let Some(mut child) = self.child.take() {
            let _wait = child.wait();
        }
    }
}

/// Spawn a group leader that forks and moves the child to its own group.
#[cfg(target_os = "linux")]
fn spawn_forked_member() -> std::io::Result<ForkedProbe> {
    let script = concat!(
        "import os, time\n",
        "pid = os.fork()\n",
        "if pid == 0:\n",
        "    os.setpgid(0, 0)\n",
        "    print(os.getpid(), flush=True)\n",
        "    time.sleep(60)\n",
        "else:\n",
        "    time.sleep(60)\n",
    );
    let mut child = Command::new("python3")
        .args(["-c", script])
        .process_group(0)
        .stdout(Stdio::piped())
        .spawn()?;
    let root = child.id();
    let group_raw =
        i32::try_from(root).map_err(|_| std::io::Error::other("the child PID fits a Unix pid"))?;
    let group = Pid::from_raw(group_raw);
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| std::io::Error::other("the probe should pipe its child PID"))?;
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _read = std::io::BufRead::read_line(&mut std::io::BufReader::new(stdout), &mut line);
        let _send = sender.send(line.trim().parse::<u32>());
    });
    let member = receiver
        .recv_timeout(Duration::from_secs(10))
        .map_err(|_| std::io::Error::other("the probe should report its forked member"))?
        .map_err(|_| std::io::Error::other("the forked member PID should be numeric"))?;
    let member_raw = i32::try_from(member)
        .map_err(|_| std::io::Error::other("the member PID fits a Unix pid"))?;
    let member_group = Pid::from_raw(member_raw);
    Ok(ForkedProbe {
        guard: GroupGuard {
            groups: [group, member_group],
            child: Some(child),
        },
        root,
        group,
        member,
    })
}

#[cfg(target_os = "linux")]
#[test]
fn a_forked_member_that_changed_groups_is_frozen() -> anyhow::Result<()> {
    use super::super::scan::{self, GroupId, ProcessId};
    use super::{TreeScan, TreeScope, freeze_descendant_groups};
    use nix::sys::signal::{Signal, killpg};
    use nix::unistd::getpgrp;

    let probe = spawn_forked_member()
        .map_err(|error| anyhow::anyhow!("the forked-member probe should start: {error}"))?;
    let ForkedProbe {
        guard: _guard,
        root,
        group,
        member,
    } = probe;
    // Stop the supervisor group first, as teardown does. The forked member
    // is in its own group and stays running until the stability scan freezes
    // that group.
    killpg(group, Signal::SIGSTOP).map_err(|error| {
        std::io::Error::other(format!("the supervisor group should stop: {error}"))
    })?;
    let tree = TreeScan::new(
        ProcessId::new(root),
        TreeScope::Descendants {
            supervisor_group: group,
            caller_group: GroupId::new(getpgrp().as_raw()),
        },
    );
    let frozen = freeze_descendant_groups(&tree, Instant::now() + Duration::from_secs(5)).map_err(
        |error| {
            std::io::Error::other(format!(
                "the forked member's new group should be frozen: {error}"
            ))
        },
    )?;
    anyhow::ensure!(
        frozen.contains(&member),
        "the forked member's group is reported frozen: {frozen:?}",
    );
    let state = scan::process_state(
        ProcessId::new(member),
        Instant::now() + Duration::from_secs(5),
    )
    .map_err(|error| {
        std::io::Error::other(format!("the forked member should be observable: {error}"))
    })?
    .ok_or_else(|| std::io::Error::other("the forked member should still exist"))?;
    anyhow::ensure!(
        state.is_stopped(),
        "the forked member must be stopped before stability: {state:?}",
    );
    Ok(())
}
