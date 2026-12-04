//! The compiler-provided attribute and derive names the gate trusts.
//!
//! Keeping the closed lists in one module makes the reviewed boundary explicit:
//! the source audit, the transcription audit and their controls all consult the
//! same arrays.

/// Attributes the compiler defines, so their expansion declares nothing.
///
/// Every name here is resolved by the compiler itself; none can be a
/// procedural macro, because a macro of the same spelling makes the attribute
/// ambiguous instead of shadowing it. The list covers the names the reviewed
/// `clap_builder` source really uses, plus the compiler attributes a library
/// plausibly adopts next: a name missing from it refuses a crate for review
/// rather than trusting an expansion the walk cannot read.
pub(super) const INERT_ATTRIBUTES: [&str; 37] = [
    // Conditional compilation.
    "cfg",
    "cfg_attr",
    // Lint levels and diagnostics.
    "allow",
    "warn",
    "deny",
    "forbid",
    "expect",
    "deprecated",
    "must_use",
    // Derivation and the helper its built-in derives read.
    "derive",
    "automatically_derived",
    "default",
    "non_exhaustive",
    // Testing.
    "test",
    "ignore",
    "should_panic",
    // Documentation and code generation.
    "doc",
    "inline",
    "cold",
    "track_caller",
    "target_feature",
    "repr",
    "coverage",
    "no_sanitize",
    "debugger_visualizer",
    // Modules, macros, and linkage.
    "path",
    "macro_export",
    "macro_use",
    "link",
    "link_name",
    "link_section",
    "no_mangle",
    "export_name",
    "used",
    // Preludes and unstable features.
    "no_std",
    "no_implicit_prelude",
    "feature",
];

/// The derives the compiler implements itself.
///
/// Every other derive names a procedural macro, whose output is appended to the
/// annotated item's scope and can therefore declare the inventory. The list is
/// the complete set the compiler provides.
pub(super) const INERT_DERIVES: [&str; 9] = [
    "Clone",
    "Copy",
    "Debug",
    "Default",
    "Eq",
    "Hash",
    "Ord",
    "PartialEq",
    "PartialOrd",
];

/// Roots whose macro namespace only the compiler defines.
///
/// A `use` path rooted at one of these cannot supply a procedural derive: the
/// compiler's built-in derives are the only derives the standard library
/// exports. A module that rebinds the root name itself voids the exemption,
/// because a local `mod std` shadows the extern crate for that module.
pub(super) const COMPILER_DERIVE_ROOTS: [&str; 3] = ["std", "core", "alloc"];
