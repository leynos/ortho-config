//! Portable validation before acting on native handles or process snapshots.
//!
//! The checks in this module are pure: they reject a malformed Job Object
//! process list (`members`) or a malformed lease frame (`transfer`) before
//! any native call can act on it. `tree_windows_job.rs` and `native.rs` are
//! the only consumers, so the adapter's unsafe boundary receives inputs that
//! are already validated. The module compiles for `windows`, `test` and `kani`,
//! so deterministic tests run the same validation on any host. The Kani
//! harness in the crate root exercises the portable confirmation decision, not
//! these checks.
use std::io;

/// Reject partial or inconsistent snapshots before acting on any member.
pub(crate) fn members(assigned: u32, listed: u32, slots: &[usize]) -> io::Result<Vec<u32>> {
    let count = usize::try_from(listed).map_err(io::Error::other)?;
    let ids = slots
        .get(..count)
        .filter(|_| assigned == listed)
        .ok_or_else(|| io::Error::other("incomplete Job Object process list"))?;
    ids.iter()
        .map(|&id| {
            u32::try_from(id)
                .ok()
                .filter(|&pid| pid != 0)
                .ok_or_else(|| io::Error::other("invalid Job Object process ID"))
        })
        .collect()
}

/// Reject null and signed pseudo handles before lookup. A rejected local
/// duplicate drops here, while a valid one transfers to the waiting parent.
pub(crate) fn transfer<H>(
    frame: &[u8],
    duplicate: impl FnOnce(usize) -> io::Result<H>,
    is_disk: impl FnOnce(&H) -> bool,
) -> io::Result<H> {
    let value = std::str::from_utf8(frame)
        .ok()
        .filter(|text| text.len() == 16 && text.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|text| i32::from_str_radix(text, 16).ok())
        .and_then(|raw| usize::try_from(raw).ok())
        .filter(|&raw| raw != 0)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid lease handle frame"))?;
    let handle = duplicate(value)?;
    if !is_disk(&handle) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "expected disk lease",
        ));
    }
    Ok(handle)
}

#[cfg(test)]
#[path = "boundary_tests.rs"]
mod tests;
