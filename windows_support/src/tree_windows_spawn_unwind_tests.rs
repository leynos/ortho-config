//! Regressions for a panicking `post_spawn` hook on Windows.
//!
//! `process-wrap` runs `post_spawn` hooks after the spawner returns, and a
//! panicking hook unwinds through `CommandWrap::spawn_with` rather than
//! returning an error. The spawner must still attempt to terminate the bound
//! root and confirm its exit before the original panic resumes, so a caller
//! that catches the panic and retains the command and supervisor does not
//! leave the root running when that cleanup succeeds. A cleanup failure is
//! reported through `tracing`, and the panic still resumes.

use super::super::observe_root_exit;
use super::BOUND;
use super::heartbeat::HeartbeatDirectory;
use super::spawn_tests::heartbeat_command;
use crate::tree::RootHandle;
use crate::tree::configure;
use crate::tree::spawn;
use process_wrap::std::{CommandWrap, CommandWrapper};
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::process::{Child, Command};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// The panic message the injected `post_spawn` hook raises.
const PANIC_MESSAGE: &str = "injected post-spawn panic";

/// A wrapper registered before tree ownership whose `post_spawn` hook panics.
#[derive(Debug)]
struct PanickingPostSpawn {
    /// Receives the raw child's identifier before the hook unwinds.
    observed: Arc<AtomicU32>,
}

impl CommandWrapper for PanickingPostSpawn {
    fn post_spawn(
        &mut self,
        _command: &mut Command,
        child: &mut Child,
        _core: &CommandWrap,
    ) -> io::Result<()> {
        self.observed.store(child.id(), Ordering::Release);
        panic_from_hook()
    }
}

/// Panic with the injected message from the `post_spawn` hook.
fn panic_from_hook() -> ! {
    panic!("injected post-spawn panic")
}

/// A `post_spawn` panic attempts to terminate the bound root before the panic
/// resumes.
///
/// The hook panics after the spawner bound and resumed the root, and after
/// recording the child identifier it saw. The panic must resume with its
/// original message, and on the successful cleanup path the retained root
/// handle must already have signalled when the catch returns, proving cleanup
/// confirmed exit before resuming the panic while the caller still retains the
/// command wrapper and the supervisor that own the Job Object.
#[test]
fn a_panicking_post_spawn_hook_terminates_the_bound_root() {
    let directory = HeartbeatDirectory::new().expect("the heartbeat directory should be created");
    let root_heartbeat = directory.file("root");
    let observed = Arc::new(AtomicU32::new(0));
    let mut wrapped = CommandWrap::from(heartbeat_command(&root_heartbeat));
    wrapped.wrap(PanickingPostSpawn {
        observed: Arc::clone(&observed),
    });
    let supervisor = configure(&mut wrapped);
    let outcome = catch_unwind(AssertUnwindSafe(|| spawn(&mut wrapped, &supervisor)));
    let payload = match outcome {
        Err(payload) => payload,
        Ok(Ok(mut child)) => {
            let _terminate = supervisor.terminate(child.as_mut(), BOUND);
            panic!("a panicking post_spawn hook must unwind the spawn");
        }
        Ok(Err(error)) => {
            panic!("a panicking post_spawn hook must unwind rather than return: {error}");
        }
    };
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .expect("the panic payload should be a string literal");
    assert!(
        message.contains(PANIC_MESSAGE),
        "the original panic message must resume unchanged: {message}",
    );
    let recorded = supervisor
        .root
        .lock()
        .expect("the root slot should not be poisoned")
        .as_ref()
        .map(RootHandle::pid)
        .expect("the spawner should have bound the root before the hook unwound");
    let seen = observed.load(Ordering::Acquire);
    assert_ne!(
        seen, 0,
        "the post_spawn hook should have observed the spawned child",
    );
    assert_eq!(
        recorded, seen,
        "the recorded root must be the child the panicking hook observed",
    );
    let retained = supervisor
        .root
        .lock()
        .expect("the root slot should not be poisoned")
        .as_ref()
        .expect("the supervisor should retain the bound root")
        .handle()
        .expect("the retained root handle should be duplicable");
    let root_exited = observe_root_exit(&retained)
        .expect("the retained root handle should report its exit without waiting");
    assert!(
        root_exited,
        "the bound root must already have exited when the panic resumes, while the command and supervisor are retained",
    );
    drop(wrapped);
    drop(supervisor);
    drop(directory);
}
