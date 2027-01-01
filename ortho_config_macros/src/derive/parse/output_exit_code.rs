//! Parsing and post-collection validation for `exit_code(...)` declarations.
//!
//! Kept in its own module so `output_attrs` stays under the 400-line ceiling
//! and the numeric mapping grammar is reviewed separately from the class
//! grammar it references. An `exit_code` may name a class declared in a later
//! `output(...)` group, so target and role checks run after all groups have
//! been collected; incomplete coverage is deliberately left to the policy
//! lint so authors can adopt a taxonomy incrementally.
//!
//! Callers: `parse_output_meta` invokes [`parse_exit_code`] for each entry and
//! `parse_input` invokes [`validate_exit_code_mappings`] once the struct's
//! attributes have been collected.

use proc_macro2::Span;
use syn::meta::ParseNestedMeta;
use syn::parse::Parse as _;
use syn::spanned::Spanned;
use syn::{Expr, Lit, MetaNameValue, Token};

use super::doc_types::{ExitCodeAttr, OutputAttrs};
use super::output_attrs::{set_once_lit, string_literal, validate_class_name};

/// Parses one `exit_code(code = 5, class = "...")` entry.
///
/// The entry names its members explicitly so neither argument is positional.
/// Both members are required: a mapping without a numeric status or without a
/// target class has no meaning.
pub(crate) fn parse_exit_code(nested: &ParseNestedMeta) -> syn::Result<ExitCodeAttr> {
    let content;
    syn::parenthesized!(content in nested.input);
    let members: syn::punctuated::Punctuated<MetaNameValue, Token![,]> =
        content.parse_terminated(MetaNameValue::parse, Token![,])?;

    let mut code_value = None;
    let mut class = None;
    for member in members {
        let Some(ident) = member.path.get_ident() else {
            return Err(unknown_exit_code_member(&member.path));
        };
        let key = ident.to_string();
        match key.as_str() {
            "code" => {
                let parsed = code_literal(&member)?;
                set_once_code(&mut code_value, parsed, &key)?;
            }
            "class" => {
                let literal = string_literal(&member, &key, "exit code")?;
                set_once_lit(&mut class, literal, &key, "exit code")?;
            }
            _ => return Err(unknown_exit_code_member(&member.path)),
        }
    }

    let (code, code_span) = code_value.ok_or_else(|| {
        syn::Error::new(
            nested.path.span(),
            "exit_code requires `code = ...`; it is the numeric status this class reports",
        )
    })?;
    let class_lit = class.ok_or_else(|| {
        syn::Error::new(
            nested.path.span(),
            "exit_code requires `class = \"...\"`; it must name a declared exit class",
        )
    })?;
    let class_name = class_lit.value();
    validate_class_name(&class_name, &class_lit)?;

    Ok(ExitCodeAttr {
        code,
        class: class_name,
        code_span,
        class_span: class_lit.span(),
        entry_span: nested.path.span(),
    })
}

/// Reports an unrecognized member of an `exit_code(...)` entry.
fn unknown_exit_code_member(path: &syn::Path) -> syn::Error {
    let key = quote::quote!(#path).to_string();
    syn::Error::new(
        path.span(),
        format!("unknown exit code member `{key}`; expected `code` or `class`"),
    )
}

/// Extracts and validates the numeric code literal from one member.
///
/// The raw literal text is parsed as an unsigned byte and rendered back for
/// comparison. That one check rejects suffixes (`5u8`), other bases (`0x5`),
/// separators (`2_5`), leading zeroes (`05`), signs (`+5`), and values above
/// 255. A negative literal is a unary expression rather than an integer
/// literal, so it takes the same rejection as any other non-integer value.
fn code_literal(member: &MetaNameValue) -> syn::Result<(u8, Span)> {
    let expr = match &member.value {
        Expr::Lit(expr) => expr,
        other => return Err(non_integer_code(other.span())),
    };
    let Lit::Int(literal) = &expr.lit else {
        return Err(non_integer_code(expr.span()));
    };
    let text = literal.token().to_string();
    let code = text
        .parse::<u8>()
        .ok()
        .filter(|parsed| parsed.to_string() == text);
    code.map(|parsed| (parsed, expr.span())).ok_or_else(|| {
        syn::Error::new(
            expr.span(),
            format!(
                "invalid exit code `{text}`; expected an unsuffixed decimal integer from 0 through 255"
            ),
        )
    })
}

/// Builds the diagnostic for a code member that is not a decimal integer.
fn non_integer_code(span: Span) -> syn::Error {
    syn::Error::new(
        span,
        "exit code `code` must be an unsuffixed decimal integer from 0 through 255",
    )
}

/// Stores a code member, rejecting a second assignment in one entry.
fn set_once_code(slot: &mut Option<(u8, Span)>, value: (u8, Span), key: &str) -> syn::Result<()> {
    if slot.is_some() {
        return Err(syn::Error::new(
            value.1,
            format!("duplicate exit code member `{key}`; assign it once per declaration"),
        ));
    }
    *slot = Some(value);
    Ok(())
}

/// Validates exit-code relationships once every `output(...)` group is parsed.
///
/// Forward references across groups are legal, so targets cannot be resolved
/// as each entry arrives. This pass rejects duplicate numbers, targets that
/// name no declared class, and a class shared by code zero and a positive
/// code. A repeated number is reported before its target is resolved, because
/// the duplicate already makes the mapping ambiguous.
pub(crate) fn validate_exit_code_mappings(output: Option<&OutputAttrs>) -> syn::Result<()> {
    let Some(parsed_output) = output else {
        return Ok(());
    };
    reject_duplicate_codes(&parsed_output.exit_codes)?;
    reject_undeclared_targets(parsed_output)?;
    reject_mixed_roles(&parsed_output.exit_codes)
}

/// Rejects a numeric code mapped more than once in one command.
fn reject_duplicate_codes(entries: &[ExitCodeAttr]) -> syn::Result<()> {
    let mut seen = std::collections::BTreeSet::new();
    for entry in entries {
        if !seen.insert(entry.code) {
            return Err(syn::Error::new(
                entry.code_span,
                format!(
                    "duplicate exit code {}; each numeric code may map to only one class per command",
                    entry.code
                ),
            ));
        }
    }
    Ok(())
}

/// Rejects a mapping whose target names no declared `exit_class`.
fn reject_undeclared_targets(output: &OutputAttrs) -> syn::Result<()> {
    for entry in &output.exit_codes {
        let declared = output
            .exit_classes
            .iter()
            .any(|class| class.name == entry.class);
        if !declared {
            return Err(syn::Error::new(
                entry.class_span,
                format!(
                    "exit code {} maps to undeclared exit class '{}'; declare exit_class(name = \"{}\", meaning = \"...\") or map to a declared class",
                    entry.code, entry.class, entry.class
                ),
            ));
        }
    }
    Ok(())
}

/// Rejects a class that appears at both code zero and a positive code.
///
/// Zero means success and a positive code means failure, so one class cannot
/// honestly describe both roles; sharing it would let a checker treat a
/// failure as success.
fn reject_mixed_roles(entries: &[ExitCodeAttr]) -> syn::Result<()> {
    let Some(zero) = entries.iter().find(|entry| entry.code == 0) else {
        return Ok(());
    };
    if let Some(positive) = entries
        .iter()
        .find(|entry| entry.code != 0 && entry.class == zero.class)
    {
        return Err(syn::Error::new(
            positive.entry_span,
            format!(
                "exit class '{}' is mapped to both code 0 and code {}; success and failure classes must stay separate",
                zero.class, positive.code
            ),
        ));
    }
    Ok(())
}
