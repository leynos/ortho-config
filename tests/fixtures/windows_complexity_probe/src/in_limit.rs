//! The Windows-only in-limit example for the complexity gate.
//!
//! `in_limit` encodes a path as UTF-16 code units the way Windows compares
//! them: it lowercases ASCII uppercase units and maps `/` to `\`. The shape is
//! one `match` with two explicit arms and a wildcard, which the metric counts
//! as a single decision, well inside the limit of 9.
//!
//! `lib.rs` compiles this module only under `cfg(windows)` and re-exports
//! `in_limit` from the crate root, so the cross-target gate scores it at the
//! shared limit of 9 and must accept it. A failure here means the threshold
//! moved or the metric stopped recognising a `match` arm as one decision.

use std::path::Path;

/// Normalizes a path the way Windows compares them.
///
/// This mirrors `windows_normalized_key` in `ortho_config`'s discovery module,
/// whose shape the gate accepts today: one `match` with two explicit arms and
/// a wildcard, well inside the limit of 9. If this example ever fails, either
/// the threshold moved or the metric stopped recognising a `match` arm as a
/// single decision, and both are worth knowing before the workspace gate
/// reports the same thing.
pub fn in_limit(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;

    path.as_os_str()
        .encode_wide()
        .map(|unit| match unit {
            65..=90 => unit + 32,
            47 => 92,
            _ => unit,
        })
        .collect()
}
