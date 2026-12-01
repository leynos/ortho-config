//! One loaded `extends` layer with both of its path forms.
//!
//! Split from `load.rs` so that module stays within the repository's 400-line
//! ceiling, and kept beside neither `load` nor `scoped` because both consume
//! it: `load` builds it, `scoped` uses its native path for identity.

use crate::MergeLayer;

/// One file in an `extends` chain, with both of its path forms.
///
/// [`MergeLayer::path`] carries the UTF-8 provenance shown to callers, which
/// cannot represent a path that is not valid Unicode. `native_path` is the
/// canonical path exactly as the filesystem reported it. De-duplication keys
/// on the native form: a lossy key would collapse two distinct files whose
/// names differ only in bytes that both map to U+FFFD.
pub(super) struct ChainLayer {
    /// The layer handed to callers, carrying UTF-8 provenance.
    pub(super) layer: MergeLayer<'static>,
    /// The canonical native path, used for identity comparisons.
    pub(super) native_path: std::path::PathBuf,
}
