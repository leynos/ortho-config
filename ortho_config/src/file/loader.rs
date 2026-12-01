//! Runtime loading entrypoints for configuration files and extends chains.

use camino::Utf8PathBuf;
use serde_json::Value as JsonValue;

use crate::{OrthoError, OrthoResult};

use cap_std::{ambient_authority, fs::Dir};
use figment::Figment;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::error::{file_error, invalid_input, not_found};
use super::extends::{get_extends, merge_parent};
use super::parser::parse_config_by_format;
use super::path::{canonicalise, normalize_cycle_key, resolve_base_path};

/// Maximum number of files in one `extends` chain, including the file that
/// starts the chain.
///
/// Resolution is iterative, so this bound caps how many files one chain can
/// read rather than guarding the process stack. It is a file-count bound, not
/// a byte or memory budget: each admitted file may still be arbitrarily large.
/// A chain that names more files than the limit fails with
/// [`OrthoError::ExtendsDepthExceeded`] before the extra file is read.
///
/// The limit counts files, not links: a configuration with no `extends` key is
/// one file deep, and a file plus its parent is two. It is public so embedders
/// can document the bound and tests can assert the boundary without restating
/// the number.
///
/// # Examples
///
/// ```rust
/// use ortho_config::MAX_EXTENDS_DEPTH;
///
/// // A chain always admits the requested file itself.
/// assert!(MAX_EXTENDS_DEPTH >= 1);
/// ```
pub const MAX_EXTENDS_DEPTH: usize = 64;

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
///
/// Existence is checked on the native path. A lossy UTF-8 round trip would
/// check a different name — every invalid byte becomes U+FFFD — so a selection
/// could be answered by a file the caller never named.
fn file_exists_and_is_regular(path: &Path) -> OrthoResult<Option<()>> {
    let (parent, name) = match parent_dir_and_name(path) {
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
fn read_file_to_string(path: &Path) -> OrthoResult<String> {
    let (parent, name) = parent_dir_and_name(path).map_err(|error| file_error(path, error))?;
    let dir = Dir::open_ambient_dir(parent, ambient_authority())
        .map_err(|error| file_error(path, error))?;
    dir.read_to_string(name)
        .map_err(|error| file_error(path, error))
}

/// Read and parse one canonical file into a [`Figment`].
fn read_figment(canonical: &Path) -> OrthoResult<Figment> {
    let data = read_file_to_string(canonical)?;
    parse_config_by_format(canonical, &data)
}

/// Resolve the parent a file extends, if any.
///
/// The base is resolved relative to `canonical` and canonicalised here, so a
/// missing or unresolvable target fails with the usual not-found diagnostic
/// before the walk attempts to admit it.
fn next_parent(figment: &Figment, canonical: &Path) -> OrthoResult<Option<PathBuf>> {
    get_extends(figment, canonical)?
        .map(|base| resolve_base_path(canonical, base))
        .transpose()
}

/// Traversal state for one `extends` chain.
///
/// A chain is linear: every file names at most one parent, so the walk never
/// branches and never unwinds. Admitted paths therefore stay in `visited` for
/// the whole traversal — a repeat is a cycle — and `stack` keeps resolution
/// order for diagnostics. The state is created per call so two chains that
/// share an ancestor are not mistaken for one cycle.
struct ExtendsWalk {
    /// Normalized canonical paths already admitted, for cycle detection.
    visited: HashSet<PathBuf>,
    /// Canonical paths in resolution order, for diagnostics.
    stack: Vec<PathBuf>,
}

impl ExtendsWalk {
    /// Start an empty walk.
    fn new() -> Self {
        Self {
            visited: HashSet::new(),
            stack: Vec::new(),
        }
    }

    /// Admit `path` as the next file in the chain.
    ///
    /// Returns `Ok(None)` when the path is absent; otherwise the canonical
    /// path, which the caller reads.
    ///
    /// A path already in the chain is a cycle. A new path when
    /// [`MAX_EXTENDS_DEPTH`] files are already admitted would make the chain
    /// deeper than the bound.
    ///
    /// The cycle check runs first, so a repeat among the admitted files is
    /// always reported as [`OrthoError::CyclicExtends`], including a repeat
    /// detected at the depth limit. A loop whose closing edge is only
    /// reachable through more files than the bound permits is reported as the
    /// depth violation instead: the bound rejects the next file before its
    /// `extends` value can be read.
    fn admit(&mut self, path: &Path) -> OrthoResult<Option<PathBuf>> {
        if file_exists_and_is_regular(path)?.is_none() {
            return Ok(None);
        }
        let canonical = canonicalise(path)?;
        let normalized = normalize_cycle_key(&canonical);
        if self.visited.contains(&normalized) {
            return Err(cycle_error(&self.stack, &canonical));
        }
        if self.stack.len() >= MAX_EXTENDS_DEPTH {
            return Err(depth_exceeded_error(&self.stack, &canonical));
        }
        self.visited.insert(normalized);
        self.stack.push(canonical.clone());
        Ok(Some(canonical))
    }
}

/// Build the diagnostic for a path that closes a loop.
fn cycle_error(stack: &[PathBuf], repeated: &Path) -> Arc<OrthoError> {
    let mut cycle: Vec<String> = stack.iter().map(|p| p.display().to_string()).collect();
    cycle.push(repeated.display().to_string());
    Arc::new(OrthoError::CyclicExtends {
        cycle: cycle.join(" -> "),
    })
}

/// Build the diagnostic for a path that would exceed [`MAX_EXTENDS_DEPTH`].
fn depth_exceeded_error(stack: &[PathBuf], rejected: &Path) -> Arc<OrthoError> {
    let mut chain: Vec<String> = stack.iter().map(|p| p.display().to_string()).collect();
    chain.push(rejected.display().to_string());
    Arc::new(OrthoError::ExtendsDepthExceeded {
        limit: MAX_EXTENDS_DEPTH,
        chain: chain.join(" -> "),
    })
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
/// Returns an [`OrthoError`] if reading or parsing the file fails, if an
/// `extends` chain is cyclic, or if it is deeper than
/// [`MAX_EXTENDS_DEPTH`].
pub fn load_config_file(path: &Path) -> OrthoResult<Option<Figment>> {
    load_config_file_inner(path)
}

/// Loads and parses one file and every ancestor it extends.
///
/// The walk is iterative: each iteration reads the current file, parses it,
/// and follows its `extends` value, so a long acyclic chain consumes no stack.
/// The chain's parsed files are collected first and then merged from the root
/// ancestor down. Figment's deep merge is not associative when a value changes
/// type — it replaces on a type change but merges two tables — so the order
/// matters and this preserves the base loader's left-associated result.
///
/// The requested file's own Figment is the merge's final child, never an empty
/// Figment, so a file with no `extends` is returned exactly as parsed:
/// callers iterating [`Figment::metadata`] see no provider the load never
/// read.
pub(super) fn load_config_file_inner(path: &Path) -> OrthoResult<Option<Figment>> {
    let mut walk = ExtendsWalk::new();
    let Some(root) = walk.admit(path)? else {
        return Ok(None);
    };
    let root_figment = read_figment(&root)?;
    let mut candidate = next_parent(&root_figment, &root)?;
    let mut parents = Vec::new();
    while let Some(next) = candidate {
        let Some(canonical) = walk.admit(&next)? else {
            return Err(not_found(&next, "extended file disappeared during load"));
        };
        let parent = read_figment(&canonical)?;
        candidate = next_parent(&parent, &canonical)?;
        parents.push(parent);
    }
    Ok(Some(merge_ancestors(root_figment, parents)))
}

/// Merge `child` over its ancestors, which are listed nearest-parent first.
///
/// The list is folded from its far end, so the root ancestor is the base and
/// each descendant is merged over it in resolution order; the requested file
/// is merged last. Merging in the other direction would be wrong for a value
/// that changes type between layers.
fn merge_ancestors(child: Figment, parents: Vec<Figment>) -> Figment {
    let mut ancestors = parents.into_iter().rev();
    let Some(root) = ancestors.next() else {
        return child;
    };
    let merged = ancestors.fold(root, |parent, descendant| merge_parent(descendant, parent));
    merge_parent(child, merged)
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
/// Returns an [`OrthoError`] if reading or parsing the file fails, if an
/// `extends` chain is cyclic, or if it is deeper than
/// [`MAX_EXTENDS_DEPTH`].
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
    let mut walk = ExtendsWalk::new();
    let mut candidate = path.to_path_buf();
    let mut values = Vec::new();
    loop {
        let Some(canonical) = walk.admit(&candidate)? else {
            return if values.is_empty() {
                Ok(None)
            } else {
                Err(not_found(
                    &candidate,
                    "extended file disappeared during load",
                ))
            };
        };
        let figment = read_figment(&canonical)?;

        // Extract this file's JSON value before following the parent, so a
        // document that cannot be represented as JSON is reported before any
        // `extends` diagnostic. JSON5 and YAML providers defer their parse
        // until the Figment is queried, so a malformed file of either format
        // fails here. Reporting that as `Merge` would lose the path and
        // misattribute a file defect to the merge stage; every other load path
        // reports the same malformed file as `File`, so this conversion keeps
        // chain composition consistent with `load_first`.
        let mut value: JsonValue = figment
            .extract()
            .map_err(|error| file_error(&canonical, error))?;
        strip_extends_key(&mut value);
        values.push((value, canonical.clone()));

        let Some(parent) = next_parent(&figment, &canonical)? else {
            break;
        };
        candidate = parent;
    }
    // The walk records the requested file first; layers are ordered
    // ancestor-first, so the leaf becomes the last entry.
    values.reverse();
    Ok(Some(values))
}
