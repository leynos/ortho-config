//! Native-path filesystem access for configuration loading.
//!
//! Existence checks and reads use the caller's native path, so a name that is
//! not valid Unicode is never replaced by its U+FFFD spelling. The parent
//! directory is opened as a `cap_std::fs::Dir` and the operation stays relative
//! to that handle; the checked path is canonicalised first, so an outward
//! symlink is resolved before the capability handle is chosen.

use std::path::Path;

use cap_std::{ambient_authority, fs::Dir};

use crate::{OrthoError, OrthoResult};

use super::error::{file_error, invalid_input};
use super::path::canonicalise;

/// The parent directory and final component of `path`, preserved natively.
///
/// An empty or root-only path has no file name, so it names nothing to read.
fn parent_dir_and_name(path: &Path) -> std::io::Result<(&std::path::Path, &std::ffi::OsStr)> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let name = path.file_name().ok_or_else(|| {
        std::io::Error::other("cannot determine file name for configuration file path")
    })?;
    Ok((parent, name))
}

/// Report whether `error` is the not-found failure from canonicalisation.
fn is_not_found(error: &OrthoError) -> bool {
    match error {
        OrthoError::File { source, .. } => source
            .downcast_ref::<std::io::Error>()
            .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound),
        _ => false,
    }
}

/// Distinguishes an absent candidate from a present regular file and rejects
/// directories or other non-file entries as invalid input.
///
/// The path is canonicalised first, so a symlink is resolved before the
/// capability handle is opened. `cap_std::fs::Dir` confines lookups to the
/// directory it names: checking the link itself would reject a symlink that
/// points outside its own directory — an absolute target, or one reached
/// through `..` — even though the target is a readable regular file. Resolving
/// first keeps that established behaviour while the metadata check and the
/// later read stay relative to the target's own parent handle.
///
/// Existence is checked on the native path. A lossy UTF-8 round trip would
/// check a different name — every invalid byte becomes U+FFFD — so a selection
/// could be answered by a file the caller never named.
pub(super) fn file_exists_and_is_regular(path: &Path) -> OrthoResult<Option<()>> {
    let canonical = match canonicalise(path) {
        Ok(canonical) => canonical,
        Err(error) if is_not_found(error.as_ref()) => return Ok(None),
        Err(error) => return Err(error),
    };
    let (parent, name) = match parent_dir_and_name(&canonical) {
        Ok(pair) => pair,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(file_error(path, error)),
    };
    let dir = match Dir::open_ambient_dir(parent, ambient_authority()) {
        Ok(dir) => dir,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(file_error(path, error)),
    };
    // `metadata`, not `symlink_metadata`: a candidate that is a symlink to a
    // regular file has always counted as a file, and only the path
    // representation is changing here.
    match dir.metadata(name) {
        Ok(metadata) if metadata.is_file() => Ok(Some(())),
        Ok(_) => Err(invalid_input(
            path,
            "configuration path is not a regular file",
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(file_error(path, error)),
    }
}

/// Reads one selected file, retaining the original native path in any error.
///
/// The path is used exactly as given: a lossy UTF-8 round trip could read a
/// different file than the caller selected.
pub(super) fn read_file_to_string(path: &Path) -> OrthoResult<String> {
    let (parent, name) = parent_dir_and_name(path).map_err(|error| file_error(path, error))?;
    let dir = Dir::open_ambient_dir(parent, ambient_authority())
        .map_err(|error| file_error(path, error))?;
    dir.read_to_string(name)
        .map_err(|error| file_error(path, error))
}
