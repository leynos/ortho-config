//! Application of the container's `trailing_var_arg` to one operand.
//!
//! clap assigns the container setting to the positional argument with the
//! highest index once every field is known, so it is applied after the
//! resolver's declaration pass rather than while one field is read. An operand
//! whose index or inclusion is unknown never receives the setting: the
//! documentation must not claim a greedy operand clap may not have.

use std::collections::HashMap;

use quote::ToTokens;

use crate::derive::parse::ClapTrailingVarArg;

use super::{Resolution, ResolvedClapArg};

/// How an operand's `trailing_var_arg` setting is determined.
#[derive(Clone)]
pub(crate) enum VarArg {
    /// A setting fixed while the token stream is expanded.
    Literal(bool),
    /// The container expression clap evaluates when it builds the command.
    ///
    /// The generated metadata evaluates the same expression, because the
    /// derive cannot read a constant or function call statically.
    Expression(Box<syn::Expr>),
}

impl std::fmt::Debug for VarArg {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Literal(value) => formatter.debug_tuple("Literal").field(value).finish(),
            Self::Expression(expression) => formatter
                .debug_tuple("Expression")
                .field(&expression.to_token_stream().to_string())
                .finish(),
        }
    }
}

impl VarArg {
    /// Creates the operand setting a readable declaration fixes.
    pub(crate) const fn literal(enabled: bool) -> Self {
        Self::Literal(enabled)
    }

    /// Renders the boolean value the generated metadata records.
    ///
    /// An expression is re-emitted rather than evaluated, so the metadata
    /// construction computes the same value clap's command build does.
    pub(crate) fn tokens(&self) -> proc_macro2::TokenStream {
        match self {
            Self::Literal(value) => quote::quote! { #value },
            Self::Expression(expression) => quote::quote! { #expression },
        }
    }
}

/// Marks the highest published operand as consuming trailing values.
///
/// clap applies the container's `trailing_var_arg` to its last positional
/// argument. The setting is skipped when any absolute index is unknown, and
/// when an unreadable operand known to sit above the highest published one
/// would receive the setting instead: in both cases the published surface
/// cannot say which operand is greedy.
pub(super) fn apply_container_trailing_var_arg(
    resolution: &mut Resolution,
    setting: &ClapTrailingVarArg,
) {
    let Some(replacement) = container_setting(setting) else {
        return;
    };
    let Some(highest) = highest_published_index(&resolution.resolved) else {
        return;
    };
    if resolution
        .hidden_operand_index
        .is_some_and(|hidden| hidden > highest)
    {
        return;
    }
    let Some(argument) = resolution.resolved.values_mut().find(|argument| {
        !argument.is_unpublished
            && argument
                .positional
                .as_ref()
                .is_some_and(|positional| positional.index == highest)
    }) else {
        return;
    };
    if let Some(positional) = argument.positional.as_mut() {
        positional.var_arg = replacement;
    }
}

/// Returns the setting to apply, or `None` when clap leaves it disabled.
fn container_setting(setting: &ClapTrailingVarArg) -> Option<VarArg> {
    match setting {
        ClapTrailingVarArg::Absent | ClapTrailingVarArg::Literal(false) => None,
        ClapTrailingVarArg::Literal(true) => Some(VarArg::Literal(true)),
        ClapTrailingVarArg::Expression(expression) => Some(VarArg::Expression(expression.clone())),
    }
}

/// Returns the highest index among the published operands.
fn highest_published_index(resolved: &HashMap<String, ResolvedClapArg>) -> Option<u16> {
    resolved
        .values()
        .filter(|argument| !argument.is_unpublished)
        .filter_map(|argument| {
            argument
                .positional
                .as_ref()
                .map(|positional| positional.index)
        })
        .max()
}
