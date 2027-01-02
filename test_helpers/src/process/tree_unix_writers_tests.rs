//! Check the writer scan honours the tree owner's deadline.
//!
//! The live path runs on every real command the runner starts. These cases use
//! a `/proc`-shaped tree so they can force the expired-bound branch a healthy
//! host never produces, and prove the bound is checked before the tree is
//! read rather than replaced by a fresh scan budget.

use super::{WRITER_SCAN_BUDGET, group_has_writers_in};
use camino::Utf8PathBuf;
use cap_std::ambient_authority;
use cap_std::fs_utf8::Dir;
use nix::unistd::Pid;
use std::io;
use std::time::{Duration, Instant};

/// A temporary `/proc`-shaped tree and its open directory handle.
struct FakeProc {
    /// The directory the check reads through.
    directory: Dir,
    /// The temporary path that owns the tree.
    path: Utf8PathBuf,
}

impl FakeProc {
    /// Create an empty fake process table named for `case`.
    fn new(case: &str) -> io::Result<Self> {
        let path = Utf8PathBuf::try_from(std::env::temp_dir().join(format!(
            "ortho-config-writer-scan-{}-{case}",
            std::process::id(),
        )))
        .map_err(|_| io::Error::other("the temporary path should be UTF-8"))?;
        Dir::create_ambient_dir_all(&path, ambient_authority())?;
        let directory = Dir::open_ambient_dir(&path, ambient_authority())?;
        Ok(Self { directory, path })
    }

    /// Write one live member of `group` into the fake tree.
    fn write_live_member(&self, group: i32) -> io::Result<()> {
        self.directory.create_dir_all("123")?;
        self.directory
            .write("123/stat", format!("123 (probe) R 1 {group} 123 0 0"))
    }

    /// Remove the temporary tree.
    fn cleanup(self) -> io::Result<()> {
        let _path = self.path;
        self.directory.remove_open_dir_all()
    }
}

#[test]
fn a_live_member_is_found_before_an_unexpired_bound() {
    let proc = FakeProc::new("live").expect("the fake tree should exist");
    proc.write_live_member(4242)
        .expect("the live member row should be written");
    let deadline = Instant::now() + Duration::from_secs(5);

    let writer = group_has_writers_in(&proc.directory, Pid::from_raw(4242), Some(deadline))
        .expect("the fake process row should be readable");

    assert!(
        writer,
        "a live member of the owned group holds the pipe open"
    );
    proc.cleanup().expect("the fake tree should be removed");
}

#[test]
fn an_expired_bound_stops_the_scan_without_reading_the_table() {
    let proc = FakeProc::new("expired").expect("the fake tree should exist");
    proc.write_live_member(4242)
        .expect("the live member row should be written");

    let error = group_has_writers_in(&proc.directory, Pid::from_raw(4242), Some(Instant::now()))
        .expect_err("a scan with no time left must report a timeout");

    assert_eq!(
        error.kind(),
        io::ErrorKind::TimedOut,
        "the failure is a timeout so the caller leaves completion unconfirmed"
    );
    proc.cleanup().expect("the fake tree should be removed");
}

#[test]
fn a_loose_bound_still_finds_a_live_writer() {
    let proc = FakeProc::new("capped").expect("the fake tree should exist");
    proc.write_live_member(4242)
        .expect("the live member row should be written");
    let loose_bound = Instant::now() + WRITER_SCAN_BUDGET + Duration::from_secs(30);

    let still_writer =
        group_has_writers_in(&proc.directory, Pid::from_raw(4242), Some(loose_bound))
            .expect("the loose bound still allows the scan");

    assert!(
        still_writer,
        "a loose scan bound must not hide a live writer"
    );
    proc.cleanup().expect("the fake tree should be removed");
}
