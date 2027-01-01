//! Parsing utilities for the `OrthoConfig` derive macro.
//!
//! Basic compile-check example:
//!
//! ```rust
//! // This trivial example exists to keep doctests compiling in this module.
//! // The parsing helpers below are internal to the macro and exercised by
//! // unit tests; this snippet simply guards against accidental doctest
//! // breakage (e.g., invalid code fences).
//! let _ = 1 + 1;
//! ```

use syn::Expr;

mod behaviour_attrs;
mod cargo_keys;
mod clap_arg;
mod clap_attrs;
mod clap_command;
mod clap_defaults;
mod clap_rename;
mod discovery_attrs;
mod doc_attrs;
mod doc_attrs_common;
mod doc_types;
mod field_attrs;
mod input;
mod literals;
mod localization;
mod output_attrs;
mod output_exit_code;
mod renderer_attrs;
mod renderer_values;
mod serde_attrs;
mod struct_attrs;
#[cfg(test)]
mod tests;
mod type_utils;

pub(crate) use behaviour_attrs::parse_behaviour_meta;
pub(crate) use clap_arg::{
    ClapArgDecl, ClapPositionalDecl, inferred_argument_shape, parse_clap_arg_decl, value_name,
};
pub(crate) use clap_attrs::{
    clap_arg_id, clap_arg_id_or_field_name, clap_field_env, clap_field_is_flattened,
    clap_field_is_subcommand, clap_member_name, is_clap_attribute, is_clap_command_attribute,
    reject_subcommand_ortho_config_attrs,
};
pub(crate) use clap_command::{
    ClapTrailingVarArg, clap_rename_all, clap_trailing_var_arg, clap_variant_name,
};
pub(crate) use clap_defaults::{ClapDefaultValue, ClapInferredDefault, clap_default_value};
pub(crate) use clap_rename::ClapRenameAll;
pub(crate) use discovery_attrs::{DiscoveryAttrs, MergeStrategy, parse_prefix};
use doc_attrs::apply_field_doc_attr;
pub(crate) use doc_types::{
    BehaviourAttrs, DocExampleAttr, DocFieldAttrs, DocLinkAttr, DocNoteAttr, DocStructAttrs,
    ExitClassAttr, ExitCodeAttr, HeadingOverrides, OutputAttrs, RenderWidthAttr, RendererFieldAttr,
    RendererRecordAttrs,
};
pub(crate) use field_attrs::{
    ProfileFieldAnnotation, ProfileFieldLabel, parse_field_attrs, parse_schema_field_attrs,
};
pub(crate) use input::{
    parse_input, parse_schema_input, reject_incompatible_flatten, reject_spellingless_config_path,
};
#[cfg(any(test, doctest))]
pub(crate) use literals::__doc_lit_str;
/// Re-exported for the `lit` tests, which reach the helpers through this
/// module's glob import. The production callers of `lit_char` now live in
/// [`struct_attrs`] and [`doc_attrs`], so without this the test-only path
/// would depend on an incidental private import surviving future splits.
#[cfg(any(test, doctest))]
pub(crate) use literals::lit_char;
pub(crate) use literals::lit_crate_path;
pub(crate) use output_attrs::parse_output_meta;
pub(crate) use output_exit_code::validate_exit_code_mappings;
pub(crate) use renderer_attrs::parse_renderer_meta;
pub(crate) use serde_attrs::{
    SerdeRenameAll, SerdeRenameRules, serde_container_is_transparent, serde_deserialized_field_key,
    serde_field_aliases, serde_field_has_custom_deserializer, serde_field_is_flattened,
    serde_field_skips_deserialization, serde_has_default, serde_rename_rules,
    serde_serialized_field_key,
};
pub(crate) use struct_attrs::{discard_unknown, parse_ortho_config, parse_struct_attrs};
pub(crate) use type_utils::{
    ClapDefaultValueShape, btree_map_inner, hash_map_inner, nested_schema_type, option_inner,
    vec_inner,
};

/// Parsed struct options shared by derive validation and code generation.
///
/// Values are kept as syntax-level metadata until generation validates and
/// emits the corresponding runtime contract.
#[derive(Default, Clone)]
pub(crate) struct StructAttrs {
    /// Environment-variable prefix, normalized to end in `_` when non-empty.
    pub prefix: Option<String>,
    /// Optional file-discovery policy and naming overrides.
    pub discovery: Option<DiscoveryAttrs>,
    /// Whether generated loading calls the post-merge hook after composition.
    pub post_merge_hook: bool,
    /// Fluent catalogue root as a dotted path (D-5); falls back to docs app name.
    pub localization_base: Option<String>,
    /// Opts the struct into profile support (roadmap 9.1.1): the generated
    /// `--profile` flag, the `<PREFIX>PROFILE` selector, the profile merge
    /// layer, and `profiles.supported = true` in agent context.
    pub profiles: bool,
    /// Container-level casing clap applies to derived argument names.
    ///
    /// Parsed from `#[command(rename_all = "...")]`; fields with literal
    /// `long`/`short` spellings or an assigned `id` keep those verbatim.
    pub clap_rename_all: ClapRenameAll,
    /// Documentation metadata copied into generated API documentation.
    pub doc: DocStructAttrs,
    /// Overrides the generated crate path for dependency aliasing.
    ///
    /// When set via `#[ortho_config(crate = "my_alias")]`, generated code
    /// references types through `my_alias::` instead of `ortho_config::`.
    pub crate_path: Option<syn::Path>,
}

/// How a field participates in command-line parsing.
///
/// The three cases are mutually exclusive: a clap subcommand selector is not a
/// configuration value, whereas a skipped field is an ordinary configuration
/// value that the author deliberately removed from the parser. Call sites that
/// only care whether an option is rendered use [`Self::is_option`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CliFieldMode {
    /// Rendered as a command-line option when the field's type supports one.
    #[default]
    Option,
    /// Excluded from the parser but still merged from other configuration
    /// layers.
    Skipped,
    /// A clap subcommand selector; never a configuration value.
    SubcommandSelector,
}

impl CliFieldMode {
    /// Whether the field is a clap subcommand selector.
    pub(crate) const fn is_subcommand(self) -> bool {
        matches!(self, Self::SubcommandSelector)
    }

    /// Whether the author excluded the field from command-line parsing.
    pub(crate) const fn is_skipped(self) -> bool {
        matches!(self, Self::Skipped)
    }

    /// Whether the field is rendered as an ordinary command-line option.
    pub(crate) const fn is_option(self) -> bool {
        matches!(self, Self::Option)
    }
}

/// Field-level attributes recognised by `#[derive(OrthoConfig)]`.
///
/// - `cli_long`/`cli_short` override generated CLI flags.
/// - `default` supplies a compile-time default expression when no layer
///   configures the field.
/// - `merge_strategy` selects how collections combine during declarative
///   merges.
/// - `skip_cli` omits the field from CLI parsing whilst leaving declarative
///   merging untouched.
/// - `cli_default_as_absent` treats clap's default value as absent during
///   merge, allowing file/env values to take precedence over CLI defaults.
/// - `is_subcommand` marks a clap subcommand selector, which is excluded from
///   configuration-field generation.
/// - `nested` opts the field's type into required-value schema composition, so
///   absent leaves inside the nested object can be enumerated.
/// - `inferred_clap_default` stores the default inferred from clap's
///   `default_value`, `default_value_t`, or `default_values_t` when
///   `cli_default_as_absent` is
///   active and no explicit `#[ortho_config(default = ...)]` is provided.
#[derive(Default, Clone)]
pub(crate) struct FieldAttrs {
    /// Long option spelling used by generated CLI metadata.
    pub cli_long: Spelling<String>,
    /// Short option spelling used by generated CLI metadata.
    pub cli_short: Spelling<char>,
    /// User expression used when no configuration layer supplies the field.
    pub default: Option<Expr>,
    /// Clap default preserved when the CLI default must be treated as absent.
    pub inferred_clap_default: Option<ClapInferredDefault>,
    /// Collection policy applied as configuration layers are composed.
    pub merge_strategy: Option<MergeStrategy>,
    /// How the field participates in command-line parsing.
    pub cli: CliFieldMode,
    /// Explicit clap argument declaration written on the field.
    ///
    /// Present when the author declared `#[arg(...)]`/`#[clap(...)]`; the
    /// documentation IR then describes clap's surface rather than the
    /// generated `OrthoConfig` parser's synthesised flags.
    pub clap_arg: Option<ClapArgDecl>,
    /// Omits a clap-provided default from the CLI merge layer.
    pub cli_default_as_absent: bool,
    /// Opts the field's type into required-value schema composition.
    pub nested: bool,
    /// Field documentation metadata copied into generated API documentation.
    pub doc: DocFieldAttrs,
    /// Disclosure classification declared by `profile_field = "..."`.
    pub profile_field: Option<ProfileFieldAnnotation>,
}

/// The three ways an author may describe a CLI spelling.
///
/// "Derive" is the default and is expressed by omitting the key. An explicit
/// literal is used verbatim. `Disabled` withholds the spelling entirely, which
/// lets a documentation-only consumer describe a handwritten parser that has
/// no such flag.
///
/// The state is a named enum rather than `Option<Option<T>>` because the inner
/// option of that shape reads as "present but empty" at every call site, and
/// the three meanings are not obvious from the type alone.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spelling<T> {
    /// No key was written; the derive computes the spelling itself.
    #[default]
    Derive,
    /// The author declared this spelling.
    Explicit(T),
    /// The author withheld this spelling with `= false`.
    Disabled,
}

impl<T> Spelling<T> {
    /// Wraps an optional parsed literal, mapping `None` to [`Self::Disabled`].
    ///
    /// The literal parsers return `Option` because "no literal" and "the
    /// literal `false`" are the same outcome to them; this turns that outcome
    /// into the spelling state the rest of the derive reasons about.
    ///
    /// # Examples
    ///
    /// ```rust,ignore
    /// # use ortho_config_macros::derive::parse::Spelling;
    /// assert_eq!(Spelling::from_opt(None), Spelling::Disabled);
    /// assert_eq!(Spelling::from_opt(Some('x')), Spelling::Explicit('x'));
    /// ```
    pub(crate) fn from_opt(value: Option<T>) -> Self {
        value.map_or(Self::Disabled, Self::Explicit)
    }

    /// Reports whether the author withheld this spelling.
    ///
    /// # Examples
    ///
    /// ```rust,ignore
    /// # use ortho_config_macros::derive::parse::Spelling;
    /// assert!(Spelling::<char>::Disabled.is_disabled());
    /// assert!(!Spelling::<char>::Derive.is_disabled());
    /// ```
    pub(crate) const fn is_disabled(&self) -> bool {
        matches!(self, Self::Disabled)
    }

    /// Takes the declared spelling, or `None` when it was derived or withheld.
    ///
    /// The production path matches the variants directly, because the CLI
    /// resolver must distinguish "derive" from "disabled" before choosing a
    /// spelling. Assertions that ask only "which literal was declared" read
    /// better through this accessor, so it is compiled for tests alone rather
    /// than left as unreachable library code.
    ///
    /// # Examples
    ///
    /// ```rust,ignore
    /// # use ortho_config_macros::derive::parse::Spelling;
    /// assert_eq!(Spelling::Explicit("name").explicit(), Some(String::from("name")));
    /// assert_eq!(Spelling::<String>::Disabled.explicit(), None);
    /// ```
    #[cfg(test)]
    pub(crate) fn explicit(self) -> Option<T> {
        match self {
            Self::Explicit(value) => Some(value),
            Self::Derive | Self::Disabled => None,
        }
    }
}

impl Spelling<char> {
    /// Overwrites the state from one parsed literal, preserving last-write-wins.
    ///
    /// # Examples
    ///
    /// ```rust,ignore
    /// # use ortho_config_macros::derive::parse::Spelling;
    /// let mut spelling = Spelling::Explicit('a');
    /// spelling.set_from_opt(None);
    /// assert_eq!(spelling, Spelling::Disabled);
    /// ```
    pub(crate) fn set_from_opt(&mut self, value: Option<char>) {
        *self = Self::from_opt(value);
    }
}

impl Spelling<String> {
    /// Overwrites the state from one parsed literal, preserving last-write-wins.
    pub(crate) fn set_from_opt(&mut self, value: Option<String>) {
        *self = Self::from_opt(value);
    }
}

impl FieldAttrs {
    /// Whether both CLI spellings were explicitly disabled.
    ///
    /// A field with neither a long nor a short option is not a flag at all, so
    /// it takes the configuration-only path that `skip_cli` already describes.
    /// This predicate is what makes the two spellings equivalent to that key:
    /// the parser carries no argument for the field, and the documentation
    /// metadata reports `cli: None`, while the environment and file metadata
    /// remain.
    ///
    /// # Examples
    ///
    /// ```rust,ignore
    /// # use ortho_config_macros::derive::parse::{FieldAttrs, Spelling};
    /// let mut attrs = FieldAttrs {
    ///     cli_long: Spelling::Disabled,
    ///     cli_short: Spelling::Disabled,
    ///     ..FieldAttrs::default()
    /// };
    /// assert!(attrs.disables_both_spellings());
    ///
    /// attrs.cli_short = Spelling::Explicit('x');
    /// assert!(!attrs.disables_both_spellings());
    /// ```
    pub(crate) const fn disables_both_spellings(&self) -> bool {
        self.cli_long.is_disabled() && self.cli_short.is_disabled()
    }
}
// weave: run 'weave explain ortho_config_macros/src/derive/parse/mod.rs' for per-hunk detail, 'weave check' to verify your resolution
