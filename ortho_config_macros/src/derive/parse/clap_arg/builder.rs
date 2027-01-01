//! Accumulation and resolution of one field's clap argument declaration.
//!
//! The builder consumes nested `arg`/`clap` keys in source order, then resolves
//! them against the field's clap argument id and Rust type. Values that cannot
//! be read statically are ignored rather than rejected: clap accepts
//! expressions, and the `OrthoConfig` derive must not reject a valid clap
//! attribute it cannot interpret.

use syn::Expr;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;

use self::keys::{is_none_reset, some_inner, spelled_char, spelled_str};
use super::super::discard_unknown;

#[path = "builder_finish.rs"]
mod finish;

#[path = "builder_keys.rs"]
mod keys;
use super::value_syntax::{
    ValueRange, action_name, argument, is_default_value_key, literal_usize, parse_bool,
    parse_lit_str, parse_value_range,
};
use super::{ClapArgDecl, ClapPositionalDecl};

/// Accumulates one field's clap declaration until the field type is known.
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag records an independent clap key or parser state."
)]
#[derive(Debug, Default)]
pub(super) struct ClapArgBuilder {
    /// Whether any clap argument attribute was present.
    seen: bool,
    /// Final state of the `long` spelling key.
    long: Spelling<String>,
    /// Final state of the `short` spelling key.
    short: Spelling<char>,
    /// Explicit value placeholder.
    value_name: Option<String>,
    /// Explicit positional index, when its value is readable.
    index: Option<u16>,
    /// Whether an `index` key was declared, readable or not.
    index_declared: bool,
    /// Whether an `index` expression may name an index or reset it.
    index_shape_unknown: bool,
    /// Explicit value-count range.
    num_args: Option<ValueRange>,
    /// Whether a clap default value was declared.
    has_default: bool,
    /// Explicit action-derived value consumption.
    takes_value: Option<bool>,
    /// Whether the declared action appends repeated values.
    action_appends: bool,
    /// Whether the declared action replaces rather than accumulates values.
    action_set: bool,
    /// Whether the declared action counts repeated occurrences.
    action_counts: bool,
    /// Whether the declared action consumes a value, before arity overrides.
    action_takes_value: Option<bool>,
    /// Whether clap hides the argument.
    hide: bool,
    /// Whether clap suppresses its accepted names.
    hide_possible_values: bool,
    /// Explicit requiredness.
    required: Option<bool>,
    /// Whether the argument consumes trailing values without `--`.
    var_arg: bool,
    /// Whether the argument requires `--`.
    last: bool,
    /// Whether clap skips the field.
    skipped: bool,
    /// Whether the field is a flattened container rather than one argument.
    flatten: bool,
    /// Whether the field selects a subcommand.
    subcommand: bool,
    /// Whether a custom `value_parser` was declared.
    value_parser_declared: bool,
    /// Whether a clap key could not be understood.
    unparsed: bool,
}

/// The state the last `long` or `short` key left behind.
///
/// clap applies these keys in source order and both accept a resettable value,
/// so a later key replaces an earlier one and may clear the spelling again.
/// Only a final [`Spelling::Absent`] state makes the argument positional.
#[derive(Debug, Default)]
enum Spelling<T> {
    /// No key was declared, or the last key reset the spelling.
    #[default]
    Absent,
    /// A bare key: clap derives the spelling from the field name.
    Derived,
    /// An explicit literal spelling.
    Explicit(T),
    /// A `Some(...)` wrapper proves the argument is named, but its literal
    /// value cannot be read.
    NamedUnreadable,
    /// A path or other expression may be a reset, so the shape is unknown.
    Unknown,
}

/// One clap argument key and the setter that records it.
type ArgumentKey = (
    &'static str,
    fn(&mut ClapArgBuilder, &ParseNestedMeta) -> syn::Result<()>,
);

/// Keys that shape how clap parses the argument, in no particular order.
const ARGUMENT_KEYS: [ArgumentKey; 9] = [
    ("long", ClapArgBuilder::set_long),
    ("short", ClapArgBuilder::set_short),
    ("value_name", ClapArgBuilder::set_value_name),
    ("value_names", ClapArgBuilder::set_value_names),
    ("index", ClapArgBuilder::set_index),
    ("num_args", ClapArgBuilder::set_num_args),
    ("action", ClapArgBuilder::set_action),
    ("raw", ClapArgBuilder::set_raw),
    ("value_parser", ClapArgBuilder::set_value_parser),
];

impl ClapArgBuilder {
    /// Reports whether the attributes declare no field-local argument.
    ///
    /// An unreadable key leaves the declaration unreadable, not absent.
    pub(super) const fn should_ignore(&self) -> bool {
        !self.seen || self.flatten || self.subcommand
    }

    /// Records that a clap argument attribute was present.
    ///
    /// An empty `#[arg()]` has no keys to consume, but it still declares the
    /// argument; clap treats it as positional.
    pub(super) const fn mark_present(&mut self) {
        self.seen = true;
    }

    /// Records one nested key from an `arg` or `clap` attribute.
    pub(super) fn consume(&mut self, meta: &ParseNestedMeta) -> syn::Result<()> {
        self.seen = true;
        if self.consume_argument_key(meta)? {
            return Ok(());
        }
        if self.consume_value_key(meta)? {
            return Ok(());
        }
        if self.consume_marker(meta)? {
            return Ok(());
        }
        discard_unknown(meta)
    }

    /// Records a key that shapes how clap parses the argument.
    fn consume_argument_key(&mut self, meta: &ParseNestedMeta) -> syn::Result<bool> {
        let Some(key) = meta.path.get_ident() else {
            return Ok(false);
        };
        let Some(record) = ARGUMENT_KEYS
            .iter()
            .find_map(|&(name, record)| (key == name).then_some(record))
        else {
            return Ok(false);
        };
        record(self, meta)?;
        Ok(true)
    }

    /// Records a key that supplies a value, visibility, or arity setting.
    fn consume_value_key(&mut self, meta: &ParseNestedMeta) -> syn::Result<bool> {
        if is_default_value_key(meta) {
            self.has_default = true;
            discard_unknown(meta)?;
        } else {
            return self.consume_toggle_key(meta);
        }
        Ok(true)
    }

    /// Records a boolean toggle that describes the argument.
    fn consume_toggle_key(&mut self, meta: &ParseNestedMeta) -> syn::Result<bool> {
        if meta.path.is_ident("hide") {
            self.hide = self.bool_argument(meta)?;
        } else if meta.path.is_ident("hide_possible_values") {
            self.hide_possible_values = self.bool_argument(meta)?;
        } else if meta.path.is_ident("required") {
            self.required = self.optional_bool_argument(meta)?;
        } else if meta.path.is_ident("trailing_var_arg") {
            self.var_arg = self.bool_argument(meta)?;
        } else if meta.path.is_ident("last") {
            self.last = self.bool_argument(meta)?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    /// Records a marker that removes the field from ordinary argument metadata.
    fn consume_marker(&mut self, meta: &ParseNestedMeta) -> syn::Result<bool> {
        if meta.path.is_ident("skip") {
            self.skipped = true;
        } else if meta.path.is_ident("from_global") {
            // `from_global` reads a parent command's global argument; the
            // field owns no argument of its own, so it has no CLI metadata.
            self.skipped = true;
        } else if meta.path.is_ident("flatten") {
            self.flatten = true;
        } else if meta.path.is_ident("subcommand") || meta.path.is_ident("external_subcommand") {
            self.subcommand = true;
        } else {
            return Ok(false);
        }
        discard_unknown(meta)?;
        Ok(true)
    }

    /// Classifies a `long`/`short` expression into the state the key leaves.
    ///
    /// A bare key derives the spelling from the field name, and `= None`
    /// resets it. A readable literal is explicit. A `Some(...)` wrapper proves
    /// the argument is named even when its literal cannot be read. Any other
    /// expression — including a bare path — may be a reset, because clap
    /// accepts `Option<&str>`/`Option<char>` for these keys, so its effect is
    /// unknown and later implicit indices are suppressed rather than guessed.
    fn classify_spelling<T>(
        &mut self,
        meta: &ParseNestedMeta,
        spelled: impl Fn(&Expr) -> Option<T>,
    ) -> syn::Result<Spelling<T>> {
        let Some(expr) = argument(meta)? else {
            return Ok(Spelling::Derived);
        };
        if is_none_reset(&expr) {
            return Ok(Spelling::Absent);
        }
        if let Some(value) = spelled(&expr) {
            return Ok(Spelling::Explicit(value));
        }
        self.unparsed = true;
        if some_inner(&expr).is_some() {
            Ok(Spelling::NamedUnreadable)
        } else {
            Ok(Spelling::Unknown)
        }
    }

    /// Records the `long` key and its optional literal spelling.
    ///
    /// `long = None` resets the spelling, so the argument is positional again
    /// unless `short` names it.
    fn set_long(&mut self, meta: &ParseNestedMeta) -> syn::Result<()> {
        self.long = self.classify_spelling(meta, spelled_str)?;
        Ok(())
    }

    /// Records the `short` key and its optional literal character.
    fn set_short(&mut self, meta: &ParseNestedMeta) -> syn::Result<()> {
        self.short = self.classify_spelling(meta, spelled_char)?;
        Ok(())
    }

    /// Records a custom `value_parser`, whose accepted values are unknown.
    ///
    /// The parser replaces clap's default, so the derive cannot infer which
    /// literals the argument accepts.
    fn set_value_parser(&mut self, meta: &ParseNestedMeta) -> syn::Result<()> {
        self.value_parser_declared = true;
        discard_unknown(meta)
    }

    /// Reads a boolean key, falling back to the generated surface when the
    /// declared value cannot be read statically.
    fn bool_argument(&mut self, meta: &ParseNestedMeta) -> syn::Result<bool> {
        if let Some(value) = parse_bool(meta)? {
            return Ok(value);
        }
        self.unparsed = true;
        Ok(false)
    }

    /// Reads an optional boolean key, marking unreadable values as unparsed.
    fn optional_bool_argument(&mut self, meta: &ParseNestedMeta) -> syn::Result<Option<bool>> {
        if let Some(value) = parse_bool(meta)? {
            return Ok(Some(value));
        }
        self.unparsed = true;
        Ok(None)
    }

    /// Records the explicit `value_name` placeholder.
    fn set_value_name(&mut self, meta: &ParseNestedMeta) -> syn::Result<()> {
        match parse_lit_str(meta)? {
            Some(value) => self.value_name = Some(value),
            None => self.unparsed = true,
        }
        Ok(())
    }

    /// Records an explicit positional index.
    fn set_index(&mut self, meta: &ParseNestedMeta) -> syn::Result<()> {
        let Some(expr) = argument(meta)? else {
            self.index_declared = true;
            self.index_shape_unknown = true;
            self.unparsed = true;
            return Ok(());
        };
        // clap's `index` setter accepts `IntoResettable<usize>`, so a literal
        // `None` restores the implicit counter for this field.
        if is_none_reset(&expr) {
            self.index = None;
            self.index_declared = false;
            self.index_shape_unknown = false;
            return Ok(());
        }
        if let Some(index) = literal_usize(&expr)? {
            self.index = Some(u16::try_from(index).map_err(|_| {
                syn::Error::new(
                    meta.path.span(),
                    "clap positional index exceeds the documentation IR's u16 range",
                )
            })?);
            self.index_declared = true;
            self.index_shape_unknown = false;
            return Ok(());
        }
        // A path or other expression may be an index or a reset, so later
        // implicit indices cannot be assigned safely.
        self.index = None;
        self.index_declared = true;
        self.index_shape_unknown = true;
        self.unparsed = true;
        Ok(())
    }

    /// Records a `num_args` range when it is written literally.
    ///
    /// A range the derive cannot read statically — a constant count, or a
    /// bound that is not a literal integer — leaves the declaration unmodelled,
    /// so the field falls back to the documented generated surface rather than
    /// advertising an arity the parser may reject.
    fn set_num_args(&mut self, meta: &ParseNestedMeta) -> syn::Result<()> {
        let range = parse_value_range(meta)?;
        if range.is_none() {
            self.unparsed = true;
        }
        self.num_args = range;
        Ok(())
    }

    /// Records whether an explicit action consumes values.
    fn set_action(&mut self, meta: &ParseNestedMeta) -> syn::Result<()> {
        let Some(action) = argument(meta)? else {
            self.unparsed = true;
            return Ok(());
        };
        let Some(name) = action_name(&action) else {
            self.unparsed = true;
            return Ok(());
        };
        // clap keeps only the final action, so a later declaration replaces
        // every action-derived flag rather than adding to it.
        self.takes_value = None;
        self.action_appends = false;
        self.action_set = false;
        self.action_counts = false;
        self.action_takes_value = None;
        match name.as_str() {
            "SetTrue" | "SetFalse" | "Help" | "HelpShort" | "HelpLong" | "Version" => {
                self.takes_value = Some(false);
                self.action_takes_value = Some(false);
            }
            "Count" => {
                self.takes_value = Some(false);
                self.action_takes_value = Some(false);
                self.action_counts = true;
            }
            "Set" => {
                self.takes_value = Some(true);
                self.action_takes_value = Some(true);
                self.action_set = true;
            }
            "Append" => {
                self.takes_value = Some(true);
                self.action_takes_value = Some(true);
                self.action_appends = true;
            }
            _ => self.unparsed = true,
        }
        Ok(())
    }
}
