//! Parsing for clap keys whose values need extra interpretation.
//!
//! A child module of the builder: the setters extend [`ClapArgBuilder`] and
//! read its private state, keeping each source file below the module-size
//! limit.

use syn::meta::ParseNestedMeta;
use syn::{Expr, Lit};

use super::super::value_syntax::{ValueRange, argument, single_char};
use super::ClapArgBuilder;

impl ClapArgBuilder {
    /// Records a `value_names` placeholder list.
    ///
    /// The IR carries one placeholder, so a single literal is retained and a
    /// list it cannot represent leaves the declaration unreadable rather than
    /// publishing a contradictory placeholder.
    pub(super) fn set_value_names(&mut self, meta: &ParseNestedMeta) -> syn::Result<()> {
        let Some(Expr::Array(array)) = argument(meta)? else {
            self.unparsed = true;
            return Ok(());
        };
        let mut names = Vec::with_capacity(array.elems.len());
        for element in array.elems {
            let Expr::Lit(syn::ExprLit {
                lit: Lit::Str(value),
                ..
            }) = element
            else {
                self.unparsed = true;
                return Ok(());
            };
            names.push(value.value());
        }
        match names.as_slice() {
            [only] => self.value_name = Some(only.clone()),
            _ => self.unparsed = true,
        }
        Ok(())
    }

    /// Records the `raw` convenience flag.
    ///
    /// clap's `raw(true)` implies `last(true)` and an open value count, so the
    /// synopsis keeps its `--` delimiter and the operand is variadic. clap
    /// fills the value count only when it is unset, so an earlier `num_args`
    /// keeps its arity; a later `last`, `num_args`, or `raw` key overrides the
    /// effect in source order.
    pub(super) fn set_raw(&mut self, meta: &ParseNestedMeta) -> syn::Result<()> {
        if self.bool_argument(meta)? {
            self.last = true;
            if self.num_args.is_none() {
                self.num_args = Some(ValueRange {
                    min: 1,
                    max: usize::MAX,
                });
            }
        } else {
            self.last = false;
        }
        Ok(())
    }
}

/// Reports whether an expression is the literal `None` reset.
pub(super) fn is_none_reset(expr: &Expr) -> bool {
    let Expr::Path(path) = expr else {
        return false;
    };
    path.qself.is_none() && path.path.is_ident("None")
}

/// Returns the single argument of a `Some(...)` call.
pub(super) fn some_inner(expr: &Expr) -> Option<&Expr> {
    let Expr::Call(call) = expr else {
        return None;
    };
    let Expr::Path(func) = &*call.func else {
        return None;
    };
    if func.qself.is_some() || !func.path.is_ident("Some") {
        return None;
    }
    let mut args = call.args.iter();
    let inner = args.next()?;
    args.next().is_none().then_some(inner)
}

/// Reads a spelled long name from a literal or `Some(literal)` expression.
pub(super) fn spelled_str(expr: &Expr) -> Option<String> {
    let literal = some_inner(expr).unwrap_or(expr);
    let Expr::Lit(syn::ExprLit {
        lit: Lit::Str(value),
        ..
    }) = literal
    else {
        return None;
    };
    Some(value.value())
}

/// Reads a spelled short character from a literal or `Some(literal)`.
pub(super) fn spelled_char(expr: &Expr) -> Option<char> {
    let literal = some_inner(expr).unwrap_or(expr);
    let Expr::Lit(lit) = literal else {
        return None;
    };
    match &lit.lit {
        Lit::Char(value) => Some(value.value()),
        Lit::Str(value) => single_char(&value.value()),
        _ => None,
    }
}
