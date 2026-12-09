//! A module that renames an imported derive through a crate-root alias.

use alloc::Inject as Debug;

/// The annotated item whose derive can append items.
#[derive(Debug)]
pub struct Marker;
