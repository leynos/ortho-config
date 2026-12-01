//! Runtime loading entrypoints for configuration files and extends chains.

use camino::Utf8PathBuf;
use serde_json::Value as JsonValue;

use crate::{OrthoError, OrthoResult};

use figment::Figment;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::error::{file_error, invalid_input};
use super::extends::{get_extends, process_extends};
use super::parser::parse_config_by_format;
use super::path::{canonicalise, normalize_cycle_key, resolve_base_path};

/// Values from a file inheritance chain, ordered ancestor-first.
///
/// When a configuration file uses `extends`, this struct captures each file's
/// values separately so that declarative merge strategies (such as append for
/// vectors) can be applied across the inheritance chain.
///
/// The first entry is the root ancestor; the last is the directly-loaded file.
#[derive(Debug, Default)]
pub struct FileLayerChain {
    /// Ordered (ancestor-first) JSON values with their source paths.
    pub values: Vec<(JsonValue, Utf8PathBuf)>,
}

/// Remove the `extends` key from a JSON value to avoid polluting the final
/// configuration.
fn strip_extends_key(value: &mut JsonValue) {
    if let JsonValue::Object(map) = value {
        map.remove("extends");
    }
}

/// Convert a canonical path to a UTF-8 path, falling back to lossy conversion.
///
/// This is only for *display and provenance*: [`Utf8PathBuf`] cannot represent
/// a path that is not valid Unicode, and the lossy fallback replaces every
/// invalid byte with U+FFFD. Filesystem access must therefore use the native
/// path — a lossy path names a different file, so using it to read would let a
/// readable `bad\u{fffd}.toml` satisfy a selection that spelled `bad\xff.toml`.
pub(crate) fn to_utf8_path(canonical: &Path) -> Utf8PathBuf {
    Utf8PathBuf::from_path_buf(canonical.to_path_buf())
        .unwrap_or_else(|p| Utf8PathBuf::from(p.to_string_lossy().into_owned()))
}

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

/// Distinguishes an absent candidate from a present regular file and rejects
/// directories or other non-file entries as invalid input.
fn file_exists_and_is_regular(path: &Path) -> OrthoResult<Option<()>> {
    let (parent, name) = match parent_dir_and_name(path) {
        Ok(pair) => pair,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(file_error(path, error)),
    };
    // `metadata`, not `symlink_metadata`: a candidate that is a symlink to a
    // regular file has always counted as a file, and only the path
    // representation is changing here.
    match std::fs::metadata(parent.join(name)) {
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
fn read_file_to_string(path: &Path) -> OrthoResult<String> {
    std::fs::read_to_string(path).map_err(|error| file_error(path, error))
}

/// Load configuration from a file, selecting the parser based on extension.
///
/// Returns `Ok(None)` if the file does not exist.
///
/// # Examples
///
/// ```rust,no_run
/// use ortho_config::load_config_file;
/// use serde::Deserialize;
/// use std::path::Path;
///
/// #[derive(Deserialize)]
/// struct Config {
///     host: String,
/// }
///
/// # fn run() -> ortho_config::OrthoResult<()> {
/// if let Some(figment) = load_config_file(Path::new("config.toml"))? {
///     let config: Config = figment
///         .extract()
///         .expect("invalid configuration file");
///     assert_eq!(config.host, "localhost");
/// }
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns an [`OrthoError`] if reading or parsing the file fails.
pub fn load_config_file(path: &Path) -> OrthoResult<Option<Figment>> {
    let mut visited = HashSet::new();
    let mut stack = Vec::new();
    load_config_file_inner(path, &mut visited, &mut stack)
}

/// Runs one file operation with canonical-path cycle detection and ancestor
/// stack tracking shared by recursive `extends` processing.
fn with_cycle_detection<T, F>(
    path: &Path,
    visited: &mut HashSet<PathBuf>,
    stack: &mut Vec<PathBuf>,
    operation: F,
) -> OrthoResult<Option<T>>
where
    F: FnOnce(&Path, &mut HashSet<PathBuf>, &mut Vec<PathBuf>) -> OrthoResult<T>,
{
    if file_exists_and_is_regular(path)?.is_none() {
        return Ok(None);
    }
    let canonical = canonicalise(path)?;
    let normalized = normalize_cycle_key(&canonical);
    if !visited.insert(normalized.clone()) {
        let mut cycle: Vec<String> = stack.iter().map(|p| p.display().to_string()).collect();
        cycle.push(canonical.display().to_string());
        return Err(std::sync::Arc::new(OrthoError::CyclicExtends {
            cycle: cycle.join(" -> "),
        }));
    }
    stack.push(canonical.clone());
    let result = operation(&canonical, visited, stack);
    visited.remove(&normalized);
    stack.pop();
    result.map(Some)
}

/// Loads and parses one file inside an existing inheritance traversal state.
///
/// The shared visited set and stack are required so nested `extends` chains
/// detect cycles across recursive calls.
pub(super) fn load_config_file_inner(
    path: &Path,
    visited: &mut HashSet<PathBuf>,
    stack: &mut Vec<PathBuf>,
) -> OrthoResult<Option<Figment>> {
    with_cycle_detection(
        path,
        visited,
        stack,
        |canonical, visited_paths, stack_paths| {
            let data = read_file_to_string(canonical)?;
            let figment = parse_config_by_format(canonical, &data)?;
            process_extends(figment, canonical, visited_paths, stack_paths)
        },
    )
}

/// Load configuration from a file as a chain of layers for declarative merging.
///
/// Unlike [`load_config_file`], this function preserves each file in an
/// `extends` chain as a separate layer. This allows the declarative merge
/// system to apply its merge strategies (for example, append for vectors)
/// across the inheritance chain.
///
/// Returns `Ok(None)` if the file does not exist.
///
/// # Examples
///
/// ```rust,no_run
/// use ortho_config::file::load_config_file_as_chain;
/// use std::path::Path;
///
/// # fn run() -> ortho_config::OrthoResult<()> {
/// if let Some(chain) = load_config_file_as_chain(Path::new("config.toml"))? {
///     // chain.values contains one entry per file in the extends chain
///     for (value, path) in &chain.values {
///         println!("Loaded {} with {} keys", path, value.as_object().map_or(0, |o| o.len()));
///     }
/// }
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns an [`OrthoError`] if reading or parsing the file fails.
pub fn load_config_file_as_chain(path: &Path) -> OrthoResult<Option<FileLayerChain>> {
    Ok(
        load_config_file_as_chain_native(path)?.map(|values| FileLayerChain {
            values: values
                .into_iter()
                .map(|(value, native_path)| (value, to_utf8_path(&native_path)))
                .collect(),
        }),
    )
}

/// Loads a chain while keeping each file's native canonical path.
///
/// Crate-internal callers that need path *identity* use this form. The public
/// [`FileLayerChain`] carries [`Utf8PathBuf`] for display and provenance, which
/// cannot represent a path that is not valid Unicode; de-duplicating on that
/// lossy value would collapse two distinct files whose names differ only in
/// bytes that map to U+FFFD.
pub(crate) fn load_config_file_as_chain_native(
    path: &Path,
) -> OrthoResult<Option<Vec<(JsonValue, PathBuf)>>> {
    let mut visited = HashSet::new();
    let mut stack = Vec::new();
    with_cycle_detection(path, &mut visited, &mut stack, load_chain_for_file)
}

/// Loads each ancestor first and appends the current file as the highest
/// precedence layer in the returned chain.
fn load_chain_for_file(
    canonical: &Path,
    visited: &mut HashSet<PathBuf>,
    stack: &mut Vec<PathBuf>,
) -> OrthoResult<Vec<(JsonValue, PathBuf)>> {
    let data = read_file_to_string(canonical)?;
    let figment = parse_config_by_format(canonical, &data)?;

    // Extract this file's JSON value. JSON5 and YAML providers defer their
    // parse until the Figment is queried, so a malformed file of either format
    // reaches this point and fails here. Reporting that as `Merge` would lose
    // the path and misattribute a file defect to the merge stage; every other
    // load path reports the same malformed file as `File`, so this conversion
    // keeps the chain composition consistent with `load_first`.
    let mut value: JsonValue = figment
        .extract()
        .map_err(|error| file_error(canonical, error))?;
    strip_extends_key(&mut value);
    let native_path = canonical.to_path_buf();

    // Get parent chain if extends is present.
    let parent_chain = if let Some(base) = get_extends(&figment, canonical)? {
        let base_canonical = resolve_base_path(canonical, base)?;
        let chain = with_cycle_detection(&base_canonical, visited, stack, load_chain_for_file)?;
        if chain.is_none() {
            return Err(file_error(
                &base_canonical,
                std::io::Error::new(std::io::ErrorKind::NotFound, "extended path does not exist"),
            ));
        }
        chain
    } else {
        None
    };

    // Build the full chain: parent chain + this file.
    let chain = match parent_chain {
        Some(mut parent) => {
            parent.push((value, native_path));
            parent
        }
        None => vec![(value, native_path)],
    };

    Ok(chain)
}
