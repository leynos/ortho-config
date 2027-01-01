//! Resolution of one clap declaration into documentation metadata.
//!
//! A child module of the builder: the methods read the builder's private state
//! and resolve the field type, keeping each source file below the module-size
//! limit.

use syn::Type;

use super::super::ClapRenameAll;
use super::super::resolvers::{self, NameChoice, RepetitionFlags, ShortChoice};
use super::super::value_syntax::{ValueRange, is_bare_bool, is_vec_field};
use super::{ClapArgBuilder, ClapArgDecl, ClapPositionalDecl, Spelling};
use crate::derive::parse::clap_attrs::{clap_arg_id, clap_member_name};

impl ClapArgBuilder {
    /// Resolves the declaration against the field's type and clap argument id.
    pub(crate) fn finish(
        self,
        field: &syn::Field,
        rename_all: ClapRenameAll,
        id_unreadable: bool,
    ) -> syn::Result<ClapArgDecl> {
        let explicit_id = if id_unreadable {
            None
        } else {
            clap_arg_id(field)?
        };
        let raw_field = clap_member_name(field)?;
        let long_choice = readable_choice::<NameChoice>(&self.long);
        let short_choice = readable_choice::<ShortChoice>(&self.short);
        let (long, short) = resolvers::spellings(resolvers::SpellingInputs {
            long: long_choice.as_ref(),
            short: short_choice.as_ref(),
            explicit_id: explicit_id.as_deref(),
            raw_field: &raw_field,
            rename_all,
        });
        let value_name = resolvers::value_name(
            self.value_name.as_deref(),
            explicit_id.as_deref(),
            &raw_field,
        );
        let is_positional =
            matches!(self.long, Spelling::Absent) && matches!(self.short, Spelling::Absent);
        let is_vec = is_vec_field(&field.ty);
        let num_args = self.num_args;
        let takes_value = self.resolve_takes_value(is_positional, &field.ty);
        let value_optional = resolvers::value_optional(takes_value, num_args, &field.ty);
        let positional = self.positional(is_positional, is_vec, num_args);

        Ok(ClapArgDecl {
            long,
            short,
            value_name,
            positional,
            takes_value,
            value_optional,
            multiple: self.resolve_multiple(is_vec, is_positional),
            hide_possible_values: self.hide_possible_values,
            hide_in_help: self.hide,
            required: resolvers::required(
                resolvers::RequirednessSignals {
                    explicit: self.required,
                    has_default: self.has_default,
                    action_takes_value: self.action_takes_value,
                },
                &field.ty,
            ),
            is_skipped: self.skipped,
            is_unreadable: self.unparsed || id_unreadable,
            has_explicit_index: self.index.is_some() || self.index_declared,
            suppresses_indices: matches!(self.long, Spelling::Unknown)
                || matches!(self.short, Spelling::Unknown)
                || self.index_shape_unknown,
            has_custom_value_parser: self.value_parser_declared,
        })
    }

    /// Combines action, arity and collection evidence for repetition.
    fn resolve_multiple(&self, is_vec: bool, is_positional: bool) -> bool {
        resolvers::multiple(
            RepetitionFlags {
                action_appends: self.action_appends,
                action_set: self.action_set,
                action_counts: self.action_counts,
                is_vec,
                is_positional,
            },
            self.num_args,
        )
    }

    /// Builds the positional settings when the argument is an operand.
    fn positional(
        &self,
        is_positional: bool,
        is_vec: bool,
        num_args: Option<ValueRange>,
    ) -> Option<ClapPositionalDecl> {
        is_positional.then(|| ClapPositionalDecl {
            index: self.index,
            variadic: resolvers::variadic(is_vec, num_args),
            var_arg: self.var_arg,
            last: self.last,
        })
    }

    /// Resolves whether the argument consumes a value.
    fn resolve_takes_value(&self, is_positional: bool, ty: &Type) -> bool {
        if is_positional {
            return true;
        }
        if let Some(range) = self.num_args {
            return range.max > 0;
        }
        if let Some(value) = self.takes_value {
            return value;
        }
        !is_bare_bool(ty)
    }
}

/// A spelling choice the resolver consumes.
trait SpellingChoice: Sized {
    /// The literal a spelled key is read as.
    type Literal: Clone;

    /// The choice a bare key records.
    fn derived() -> Self;

    /// The choice an explicit literal records.
    fn explicit(literal: Self::Literal) -> Self;
}

impl SpellingChoice for NameChoice {
    type Literal = String;

    fn derived() -> Self {
        Self::Derived
    }

    fn explicit(literal: String) -> Self {
        Self::Explicit(literal)
    }
}

impl SpellingChoice for ShortChoice {
    type Literal = char;

    fn derived() -> Self {
        Self::Derived
    }

    fn explicit(literal: char) -> Self {
        Self::Explicit(literal)
    }
}

/// Returns the readable choice when the final key names the argument.
///
/// A reset, an unreadable wrapper, and an unknown expression assign no
/// readable spelling; the declaration's other flags record why.
fn readable_choice<C: SpellingChoice>(spelling: &Spelling<C::Literal>) -> Option<C> {
    match spelling {
        Spelling::Derived => Some(C::derived()),
        Spelling::Explicit(literal) => Some(C::explicit(literal.clone())),
        Spelling::Absent | Spelling::NamedUnreadable | Spelling::Unknown => None,
    }
}
