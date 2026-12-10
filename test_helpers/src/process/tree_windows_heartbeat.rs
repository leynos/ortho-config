//! Heartbeat files for the Windows Job Object probe processes.
//!
//! Each probe appends one byte per interval to the file named by its
//! environment variable. A parent samples the file length and waits for it to
//! grow, which proves the process was still running after an earlier sample.
//! The probe receives an absolute path, so the parent directory is opened as a
//! capability and the file is addressed relative to it.

use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often a probe appends one heartbeat byte.
pub(super) const INTERVAL: Duration = Duration::from_millis(50);

/// How long a probe keeps beating after its readiness report.
const PROBE_LIFETIME: Duration = Duration::from_secs(60);

/// Open the parent directory of `path` and return it with the file name.
fn open_parent(path: &Path) -> io::Result<(Dir, OsString)> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "heartbeat path has no parent")
    })?;
    let name = path
        .file_name()
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "heartbeat path has no file name",
            )
        })?
        .to_owned();
    let directory = Dir::open_ambient_dir(parent, ambient_authority())?;
    Ok((directory, name))
}

/// Append one byte to the file named by `variable` until the probe is killed.
///
/// Each beat is a separate append, so a parent that observes a longer file
/// knows the probe was running after an earlier sample.
pub(super) fn heartbeats(variable: &str) {
    let Some(path) = std::env::var_os(variable).map(PathBuf::from) else {
        std::thread::sleep(PROBE_LIFETIME);
        return;
    };
    let Ok((directory, name)) = open_parent(&path) else {
        return;
    };
    let deadline = Instant::now() + PROBE_LIFETIME;
    while Instant::now() < deadline {
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        if let Ok(mut file) = directory.open_with(&name, &options) {
            let _write_result = file.write_all(b".");
        }
        std::thread::sleep(INTERVAL);
    }
}

/// The current length of a heartbeat file, or zero before it exists.
pub(super) fn length(path: &Path) -> io::Result<u64> {
    let (directory, name) = open_parent(path)?;
    match directory.metadata(&name) {
        Ok(metadata) => Ok(metadata.len()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(error) => Err(error),
    }
}

/// Wait until a heartbeat file grows past `previous`, returning its new size.
pub(super) fn wait_for_growth(path: &Path, previous: u64, limit: Duration) -> io::Result<u64> {
    let deadline = Instant::now() + limit;
    loop {
        let current = length(path)?;
        if current > previous {
            return Ok(current);
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "the probe heartbeat at {} did not grow within {limit:?}",
                    path.display(),
                ),
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
