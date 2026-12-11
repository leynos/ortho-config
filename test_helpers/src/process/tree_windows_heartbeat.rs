//! Heartbeat files for the Windows Job Object probe processes.
//!
//! Each probe appends one byte per interval to the file named by its
//! environment variable. A parent samples the file length and waits for it to
//! grow, which proves the process was still running after an earlier sample.
//! This is test-only Windows support; `cap-std` is a Unix-only dependency of
//! this crate, so the heartbeat files use `std::fs` on paths the parent
//! supplies under the system temporary directory.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often a probe appends one heartbeat byte.
pub(super) const INTERVAL: Duration = Duration::from_millis(50);

/// How long a probe keeps beating after its readiness report.
const PROBE_LIFETIME: Duration = Duration::from_secs(60);

/// Append one byte to the file named by `variable` until the probe is killed.
///
/// Each beat is a separate append, so a parent that observes a longer file
/// knows the probe was running after an earlier sample.
pub(super) fn heartbeats(variable: &str) {
    let Some(path) = std::env::var_os(variable).map(PathBuf::from) else {
        std::thread::sleep(PROBE_LIFETIME);
        return;
    };
    let deadline = Instant::now() + PROBE_LIFETIME;
    while Instant::now() < deadline {
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _write_result = file.write_all(b".");
        }
        std::thread::sleep(INTERVAL);
    }
}

/// The current length of a heartbeat file, or zero before it exists.
pub(super) fn length(path: &Path) -> io::Result<u64> {
    match std::fs::metadata(path) {
        Ok(metadata) => Ok(metadata.len()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(0),
        Err(error) => Err(error),
    }
}

/// Wait for two successive growths past `previous`, returning the later size.
///
/// The second growth starts after the first sample, so it proves the probe was
/// still beating after the caller's last action rather than only before it.
pub(super) fn wait_for_two_growths(path: &Path, previous: u64, limit: Duration) -> io::Result<u64> {
    let first = wait_for_growth(path, previous, limit)?;
    wait_for_growth(path, first, limit)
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
