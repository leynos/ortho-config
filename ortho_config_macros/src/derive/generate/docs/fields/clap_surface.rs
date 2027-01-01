//! Resolution of clap-declared CLI surface for documentation metadata.
//!
//! Declarations are recorded per field; positional indices depend on the whole
//! struct, so they are assigned here once every field is known. Explicit
//! indices are preserved, and the implicit counter matches `clap_builder`.

use std::collections::HashMap;

use syn::ext::IdentExt;

use self::trailing::{VarArg, apply_container_trailing_var_arg};
use crate::derive::parse::{
    ClapArgDecl, ClapPositionalDecl, ClapTrailingVarArg, FieldAttrs, clap_field_is_flattened,
    clap_field_is_subcommand, inferred_argument_shape, is_clap_attribute, value_name,
};

/// One field's resolved clap CLI surface.
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag records an independent clap argument property."
)]
#[derive(Debug, Clone)]
pub(super) struct ResolvedClapArg {
    /// Resolved long flag, absent for a positional operand.
    pub(super) long: Option<String>,
    /// Resolved short flag, absent when the declaration supplies none.
    pub(super) short: Option<char>,
    /// Explicit or clap-derived value placeholder.
    pub(super) value_name: String,
    /// Positional settings, present only for an operand.
    pub(super) positional: Option<ResolvedPositional>,
    /// Whether the argument consumes a value.
    pub(super) takes_value: bool,
    /// Whether the value may be omitted.
    pub(super) value_optional: bool,
    /// Whether the argument accepts repeated values.
    pub(super) multiple: bool,
    /// Whether clap hides the argument from help output.
    pub(super) hide_in_help: bool,
    /// Resolved clap requiredness.
    pub(super) required: bool,
    /// Whether clap skips the field entirely.
    pub(super) is_skipped: bool,
    /// Whether the argument must not be published because its absolute
    /// positional index is unknown.
    pub(super) is_unpublished: bool,
    /// Whether a custom `value_parser` hides the argument's accepted literals.
    pub(super) has_custom_value_parser: bool,
    /// Whether clap suppresses its accepted names.
    pub(super) hide_possible_values: bool,
}

/// Positional settings with the field's index resolved.
#[derive(Debug, Clone)]
pub(super) struct ResolvedPositional {
    /// One-based positional index.
    pub(super) index: u16,
    /// Whether clap assigned the index implicitly rather than from an
    /// `index` key.
    pub(super) implicit: bool,
    /// Whether the operand accepts more than one value.
    pub(super) variadic: bool,
    /// How the operand's trailing-value setting is recorded.
    pub(super) var_arg: VarArg,
    /// Whether the operand is reachable only through `--`.
    pub(super) last: bool,
}

/// Resolves every clap argument the source struct describes.
///
/// A field with a readable declaration is described from it. When the struct
/// carries a clap helper — a struct-level `#[command(...)]`/`#[clap(...)]`, or a
/// field-level argument, flattened container, or subcommand selector — the
/// struct necessarily derives a clap trait, so a field with no declaration is a
/// clap-derived argument as well:
/// it is a positional operand unless its type is a bare `bool`, which clap
/// rejects as a positional switch. A struct with no declaration at all is
/// indistinguishable from a configuration-only type, so its fields stay absent
/// from the map and keep the generated `OrthoConfig` surface.
pub(super) fn resolve_clap_args(
    fields: &[syn::Field],
    attrs: &[FieldAttrs],
    has_clap_container: bool,
    container_trailing_var_arg: &ClapTrailingVarArg,
) -> syn::Result<HashMap<String, ResolvedClapArg>> {
    let mut resolution = Resolution {
        next_index: 1,
        indices_unknown: false,
        hidden_operand_index: None,
        declares_arguments: has_clap_container || declares_clap_arguments(fields)?,
        resolved: HashMap::new(),
    };
    for (field, field_attrs) in fields.iter().zip(attrs) {
        resolution.field(field, field_attrs)?;
    }
    if !resolution.indices_unknown {
        apply_container_trailing_var_arg(&mut resolution, container_trailing_var_arg);
    }
    Ok(resolution.resolved)
}

/// Accumulates resolved arguments while clap's implicit counter advances.
///
/// A flattened container contributes operands the derive cannot count, and an
/// unreadable spelling can leave an earlier argument's shape unknown, so an
/// implicit index assigned after either would be a guess; `indices_unknown`
/// records that state.
struct Resolution {
    /// The next implicit positional index clap assigns.
    next_index: u16,
    /// Whether a later implicit index cannot be assigned safely.
    indices_unknown: bool,
    /// Highest index of an unreadable operand omitted from `resolved`.
    ///
    /// clap still places it, so the container's `trailing_var_arg` may belong
    /// to that operand rather than to the highest published one.
    hidden_operand_index: Option<u16>,
    /// Whether the struct declares any clap command surface.
    declares_arguments: bool,
    /// Arguments resolved so far, keyed by field name.
    resolved: HashMap<String, ResolvedClapArg>,
}

impl Resolution {
    /// Resolves one field and updates the shared counter state.
    fn field(&mut self, field: &syn::Field, attrs: &FieldAttrs) -> syn::Result<()> {
        let Some(name) = field.ident.as_ref() else {
            return Ok(());
        };
        if clap_field_is_flattened(field)? {
            self.indices_unknown = true;
            return Ok(());
        }
        if let Some(decl) = &attrs.clap_arg {
            return self.declared(field, name, decl);
        }
        self.inferred(field, name)
    }

    /// Resolves a field that carries a clap declaration.
    fn declared(
        &mut self,
        field: &syn::Field,
        name: &syn::Ident,
        decl: &ClapArgDecl,
    ) -> syn::Result<()> {
        if decl.is_unreadable {
            self.indices_unknown |= decl.suppresses_indices;
            self.record_hidden_operand(decl);
            advance_unreadable_operand(field, decl, &mut self.next_index)?;
            return Ok(());
        }
        let argument = resolve_declared_argument(field, decl, &mut self.next_index)?;
        self.insert(name, argument);
        Ok(())
    }

    /// Records the positional index of an operand left out of `resolved`.
    /// clap still places the operand, so a container-level `trailing_var_arg`
    /// may belong to it rather than to a lower published operand. Only a
    /// readable index is recorded; an unreadable one suppresses the setting.
    fn record_hidden_operand(&mut self, decl: &ClapArgDecl) {
        if decl.is_skipped {
            return;
        }
        let Some(positional) = decl.positional.as_ref() else {
            return;
        };
        let index = if decl.has_explicit_index {
            positional.index
        } else {
            Some(self.next_index)
        };
        if let Some(known) = index {
            let hidden = self
                .hidden_operand_index
                .map_or(known, |current| current.max(known));
            self.hidden_operand_index = Some(hidden);
        }
    }

    /// Resolves a field that relies on the struct's clap command surface.
    fn inferred(&mut self, field: &syn::Field, name: &syn::Ident) -> syn::Result<()> {
        if let Some(argument) =
            infer_if_declared_argument(field, name, self.declares_arguments, &mut self.next_index)?
        {
            self.insert(name, argument);
        }
        Ok(())
    }

    /// Records one argument with index suppression applied.
    fn insert(&mut self, name: &syn::Ident, argument: ResolvedClapArg) {
        self.resolved.insert(
            name.to_string(),
            suppress_if_index_unknown(argument, self.indices_unknown),
        );
    }
}

/// Marks an argument unpublished when its absolute index is unknown.
///
/// A flattened container's own operands are invisible to the parent derive,
/// and an unreadable spelling can hide whether an earlier argument consumed an
/// index, so a later implicit index may be wrong. Named options and explicitly
/// indexed operands keep their documented surface.
fn suppress_if_index_unknown(
    mut argument: ResolvedClapArg,
    indices_unknown: bool,
) -> ResolvedClapArg {
    let index_unknown = indices_unknown
        && argument
            .positional
            .as_ref()
            .is_some_and(|positional| positional.implicit);
    argument.is_unpublished = index_unknown;
    argument
}

/// Resolves one field from its readable clap declaration.
fn resolve_declared_argument(
    field: &syn::Field,
    decl: &ClapArgDecl,
    next_index: &mut u16,
) -> syn::Result<ResolvedClapArg> {
    let positional = if decl.is_skipped {
        None
    } else {
        decl.positional
            .as_ref()
            .map(|positional| resolve_positional(field, positional, next_index))
            .transpose()?
    };
    Ok(ResolvedClapArg {
        long: decl.long.clone(),
        short: decl.short,
        value_name: decl.value_name.clone(),
        positional,
        takes_value: decl.takes_value,
        value_optional: decl.value_optional,
        multiple: decl.multiple,
        hide_possible_values: decl.hide_possible_values,
        hide_in_help: decl.hide_in_help,
        required: decl.required,
        is_skipped: decl.is_skipped,
        is_unpublished: false,
        has_custom_value_parser: decl.has_custom_value_parser,
    })
}

/// Advances the implicit index counter for an unreadable operand.
///
/// The field's CLI metadata is omitted because part of its declaration could
/// not be read, but clap still assigns it the next implicit index when it names
/// no index of its own. Later declared operands must count it, or their
/// documented index drifts from the index clap parses.
fn advance_unreadable_operand(
    field: &syn::Field,
    decl: &ClapArgDecl,
    next_index: &mut u16,
) -> syn::Result<()> {
    let implicit_operand =
        !decl.is_skipped && decl.positional.is_some() && !decl.has_explicit_index;
    if implicit_operand {
        advance_index(field, next_index)?;
    }
    Ok(())
}

/// Infers an argument only for an undeclared field of a clap command.
///
/// A declaration the derive cannot read is left out: synthesising a positional
/// might contradict a `long` the unreadable tokens hide.
fn infer_if_declared_argument(
    field: &syn::Field,
    name: &syn::Ident,
    declares_arguments: bool,
    next_index: &mut u16,
) -> syn::Result<Option<ResolvedClapArg>> {
    if !declares_arguments || field.attrs.iter().any(is_clap_attribute) {
        return Ok(None);
    }
    infer_undeclared_argument(field, name, next_index)
}

/// Reports whether the struct is a clap command with fields of its own.
///
/// A clap helper attribute only compiles when a clap derive registered it, so
/// any one of them proves the struct is a clap command: an argument
/// declaration, a flattened container whose arguments join this command's
/// list, or a subcommand selector. The selector itself owns no argument and is
/// excluded from the field metadata and the positional counter.
fn declares_clap_arguments(fields: &[syn::Field]) -> syn::Result<bool> {
    for field in fields {
        if field_declares_clap_argument(field)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Reports whether one field proves the struct is a clap command.
fn field_declares_clap_argument(field: &syn::Field) -> syn::Result<bool> {
    let declares = field.attrs.iter().any(is_clap_attribute);
    Ok(declares || clap_field_is_flattened(field)? || clap_field_is_subcommand(field)?)
}

/// Describes a field that clap derives an argument for without a declaration.
///
/// The field is a positional operand: clap creates no long or short flag for a
/// field that names neither. A bare `bool` is left to the generated surface
/// because clap derives `SetTrue` for it and then rejects a value-less
/// positional switch, so such a struct cannot be a valid clap command.
fn infer_undeclared_argument(
    field: &syn::Field,
    name: &syn::Ident,
    next_index: &mut u16,
) -> syn::Result<Option<ResolvedClapArg>> {
    if clap_field_is_subcommand(field)? || clap_field_is_flattened(field)? {
        return Ok(None);
    }
    let shape = inferred_argument_shape(&field.ty);
    if shape.is_bool {
        return Ok(None);
    }
    let raw_field = name.unraw().to_string();
    let declared = ClapPositionalDecl {
        index: None,
        variadic: shape.is_repeated,
        var_arg: false,
        last: false,
    };
    Ok(Some(ResolvedClapArg {
        long: None,
        short: None,
        value_name: value_name(None, None, &raw_field),
        positional: Some(resolve_positional(field, &declared, next_index)?),
        takes_value: true,
        value_optional: shape.is_value_optional,
        multiple: shape.is_repeated,
        hide_in_help: false,
        required: !shape.is_optional,
        is_skipped: false,
        is_unpublished: false,
        has_custom_value_parser: false,
        hide_possible_values: false,
    }))
}

/// Resolves one positional declaration, advancing the implicit index counter.
fn resolve_positional(
    field: &syn::Field,
    positional: &ClapPositionalDecl,
    next_index: &mut u16,
) -> syn::Result<ResolvedPositional> {
    let index = match positional.index {
        Some(index) => index,
        None => advance_index(field, next_index)?,
    };

    Ok(ResolvedPositional {
        index,
        implicit: positional.index.is_none(),
        variadic: positional.variadic,
        var_arg: VarArg::literal(positional.var_arg),
        last: positional.last,
    })
}

/// Assigns clap's next implicit positional index.
fn advance_index(field: &syn::Field, next_index: &mut u16) -> syn::Result<u16> {
    let index = *next_index;
    *next_index = next_index.checked_add(1).ok_or_else(|| {
        syn::Error::new_spanned(
            field,
            "too many positional arguments; the documentation IR stores clap indices as u16",
        )
    })?;
    Ok(index)
}

#[path = "clap_surface_trailing.rs"]
mod trailing;

#[cfg(test)]
#[path = "clap_surface_test_support.rs"]
mod test_support;

#[cfg(test)]
#[path = "clap_surface_key_tests.rs"]
mod key_tests;

#[cfg(test)]
#[path = "clap_surface_proptests.rs"]
mod proptests;

#[cfg(test)]
#[path = "clap_surface_tests.rs"]
mod tests;
