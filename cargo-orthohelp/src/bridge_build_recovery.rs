//! Decide whether an interrupted build's writer is gone.
//!
//! The marker file outlives an owner that was killed mid-build, and the OS
//! build lock does not: the kernel releases it when the owner dies. A caller
//! that holds that lock and still finds the marker therefore knows the owner
//! is gone, but not that the Cargo it started is. Cargo takes an exclusive
//! lock on `<target>/<profile>/.cargo-lock` (or `<target>/<triple>/<profile>/`
//! when building for a triple) for as long as it builds, so a lock nobody
//! holds is the evidence that no Cargo is still writing to the target.

use cap_std::fs_utf8::{Dir, OpenOptions};
use fs4::{FileExt, TryLockError};
use std::io;

/// Name of the lock Cargo holds in a profile directory while it builds.
const CARGO_LOCK: &str = ".cargo-lock";

/// Return the relative path of a Cargo build lock that is held, if any.
///
/// Looks in the target directory itself and in directories one and two levels
/// below it, which covers `<profile>` and `<triple>/<profile>`. A lock file
/// that cannot be opened or probed is reported as held: recovery must not
/// proceed on evidence it could not read.
///
/// # Errors
///
/// Returns an error when the target directory cannot be listed.
pub(super) fn held_cargo_lock(target: &Dir) -> io::Result<Option<String>> {
    let mut found = None;
    visit(target, "", 2, &mut found)?;
    Ok(found)
}

/// Probe `directory` for a Cargo lock and descend `depth` more levels.
fn visit(directory: &Dir, prefix: &str, depth: u32, found: &mut Option<String>) -> io::Result<()> {
    if found.is_some() {
        return Ok(());
    }
    if lock_is_held(directory) {
        *found = Some(format!("{prefix}{CARGO_LOCK}"));
        return Ok(());
    }
    if depth == 0 {
        return Ok(());
    }
    for listed in directory.entries()? {
        let entry = listed?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name()?;
        let Ok(child) = entry.open_dir() else {
            // A directory that cannot be searched may hold a held lock.
            *found = Some(format!("{prefix}{name}/ (unreadable)"));
            return Ok(());
        };
        visit(&child, &format!("{prefix}{name}/"), depth - 1, found)?;
    }
    Ok(())
}

/// Whether `directory` holds a `.cargo-lock` that another process has locked.
fn lock_is_held(directory: &Dir) -> bool {
    let Ok(opened) = directory.open_with(CARGO_LOCK, OpenOptions::new().read(true).write(true))
    else {
        // Absent is the common case; a file that exists but cannot be opened
        // is not proof that nothing holds it.
        return directory.try_exists(CARGO_LOCK).unwrap_or(true);
    };
    let file = opened.into_std();
    match FileExt::try_lock(&file) {
        Ok(()) => {
            // Released again with the handle; nothing was holding it.
            let _released = FileExt::unlock(&file);
            false
        }
        Err(TryLockError::WouldBlock | TryLockError::Error(_)) => true,
    }
}
