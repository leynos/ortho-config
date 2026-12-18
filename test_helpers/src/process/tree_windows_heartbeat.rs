//! Heartbeat files for the Windows Job Object probe processes.
//!
//! Each probe appends one byte per interval to the file named by its
//! environment variable. A parent samples the file length and waits for it to
//! grow, which proves the process was still running after an earlier sample.
//! This is test-only Windows support. Paths are supplied by the parent under
//! the system temporary directory, and every filesystem operation goes through
//! a `cap_std` directory handle opened from that directory.

use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// How often a probe appends one heartbeat byte.
pub(super) const INTERVAL: Duration = Duration::from_millis(50);

/// How long a probe keeps beating after its readiness report.
const PROBE_LIFETIME: Duration = Duration::from_secs(60);

/// A unique temporary directory that owns the heartbeat files of one probe.
///
/// Dropping this guard removes the directory and its files, so a failing
/// regression does not leave artefacts behind. Callers hold it after the
/// process and job owners so cleanup happens once the tree is closed.
pub(super) struct HeartbeatDirectory {
    /// The directory path created for this probe.
    path: PathBuf,
}

impl HeartbeatDirectory {
    /// Create a fresh heartbeat directory, retrying on a stale name clash.
    pub(super) fn new() -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let temp = std::env::temp_dir();
        let root = Dir::open_ambient_dir(&temp, ambient_authority())?;
        for _ in 0..64 {
            let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!(
                "ortho-config-job-heartbeat-{}-{sequence}",
                std::process::id(),
            );
            match root.create_dir(&name) {
                Ok(()) => {
                    return Ok(Self {
                        path: temp.join(name),
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other(
            "could not create a unique heartbeat directory",
        ))
    }

    /// The path for one named heartbeat file inside this directory.
    pub(super) fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for HeartbeatDirectory {
    fn drop(&mut self) {
        let Ok((parent, name)) = split_heartbeat_path(&self.path) else {
            return;
        };
        let Ok(directory) = Dir::open_ambient_dir(parent, ambient_authority()) else {
            return;
        };
        let _cleanup = directory.remove_dir_all(name);
    }
}

/// Split a heartbeat path into its parent directory and file name.
fn split_heartbeat_path(path: &Path) -> io::Result<(&Path, &Path)> {
    let parent = path.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "a heartbeat path must name a directory and file",
        )
    })?;
    let name = path.file_name().map(Path::new).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "a heartbeat path must name a file",
        )
    })?;
    Ok((parent, name))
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
    let deadline = Instant::now() + PROBE_LIFETIME;
    while Instant::now() < deadline {
        append_beat(&path);
        std::thread::sleep(INTERVAL);
    }
}

/// Append one heartbeat byte to `path`, ignoring a transient open failure.
fn append_beat(path: &Path) {
    let Ok((parent, name)) = split_heartbeat_path(path) else {
        return;
    };
    let Ok(directory) = Dir::open_ambient_dir(parent, ambient_authority()) else {
        return;
    };
    let mut options = OpenOptions::new();
    options.create(true);
    options.append(true);
    if let Ok(mut file) = directory.open_with(name, &options) {
        let _write_result = file.write_all(b".");
    }
}

/// The current length of a heartbeat file, or zero before it exists.
pub(super) fn length(path: &Path) -> io::Result<u64> {
    let (parent, name) = split_heartbeat_path(path)?;
    let directory = match Dir::open_ambient_dir(parent, ambient_authority()) {
        Ok(directory) => directory,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(error),
    };
    match directory.metadata(name) {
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
