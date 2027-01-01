//! CLI metadata token generation for documentation fields.
//!
//! A field with an explicit clap declaration is described by clap's surface:
//! positionals carry an index and no flag spelling, and value names come from
//! the declaration or clap's casing rule. A field without one keeps the
//! generated `OrthoConfig` parser's surface, which the configuration loader
//! itself uses. The exception is a struct that declares any clap argument:
//! clap then parses every field, so an undeclared field is documented as the
//! positional operand clap derives for it.

use proc_macro2::TokenStream;
use quote::quote;

use crate::derive::build::CliFieldMetadata;
use crate::derive::generate::docs::{option_char_tokens, option_string_tokens};
use crate::derive::parse::{clap_field_is_flattened, is_clap_attribute};

use super::clap_surface::ResolvedClapArg;
use super::shapes::FieldContext;
use super::tokens::build_possible_values;
use super::value_types::{ValueTypeModel, is_multi_value};

/// Builds one field's optional CLI metadata.
pub(super) fn build_cli_tokens(
    context: &FieldContext<'_>,
    clap: Option<&ResolvedClapArg>,
    generated: Option<&CliFieldMetadata>,
    krate: &TokenStream,
) -> syn::Result<TokenStream> {
    // A flattened container surfaces its children's arguments under the
    // parent command; the container's own name is not an argument. Projecting
    // those children is roadmap 12.3.1, so the container publishes no CLI
    // metadata rather than a flag clap does not accept.
    if clap_field_is_flattened(context.field)? {
        return Ok(quote! { None });
    }
    if let Some(decl) = clap {
        if decl.is_skipped || decl.is_unpublished {
            return Ok(quote! { None });
        }
        return Ok(clap_tokens(decl, context, krate));
    }
    // A declaration the derive could not model must not be replaced by the
    // generated parser's flags: clap owns that argument, so advertising a
    // synthesized flag would describe an invocation the parser rejects. The
    // field is documented without CLI surface until the declaration is
    // readable (a literal value, or the standalone derive in roadmap 12.3.1).
    if has_unreadable_declaration(context.field)? {
        return Ok(quote! { None });
    }
    if context.attrs.cli.is_skipped() {
        return Ok(quote! { None });
    }
    let meta = generated.ok_or_else(|| {
        syn::Error::new_spanned(
            context.name,
            "missing CLI metadata for field; this is a macro bug",
        )
    })?;
    Ok(generated_tokens(meta, context, krate))
}

/// Emits metadata for a field whose CLI surface clap declares.
fn clap_tokens(
    decl: &ResolvedClapArg,
    context: &FieldContext<'_>,
    krate: &TokenStream,
) -> TokenStream {
    let long = option_string_tokens(decl.long.as_deref());
    let short = option_char_tokens(decl.short);
    let value_name = option_string_tokens(
        context
            .attrs
            .doc
            .cli_value_name
            .as_deref()
            .or(Some(decl.value_name.as_str())),
    );
    let multiple = decl.multiple;
    let takes_value = decl.takes_value;
    let value_optional = decl.value_optional;
    let hide_in_help = decl.hide_in_help || context.attrs.doc.cli_hide_in_help;
    let possible_values = clap_possible_values(decl, context, krate);
    let positional = decl.positional.as_ref().map_or_else(
        || quote! { None },
        |positional| {
            let index = positional.index;
            let variadic = positional.variadic;
            let var_arg = positional.var_arg.tokens();
            let last = positional.last;
            quote! {
                Some(
                    #krate::docs::PositionalMetadata::new(#index)
                        .with_variadic(#variadic)
                        .with_var_arg(#var_arg)
                        .with_last(#last),
                )
            }
        },
    );

    quote! {
        Some(#krate::docs::CliMetadata {
            long: #long,
            short: #short,
            value_name: #value_name,
            multiple: #multiple,
            takes_value: #takes_value,
            value_optional: #value_optional,
            possible_values: #possible_values,
            hide_in_help: #hide_in_help,
            positional: #positional,
        })
    }
}

/// Selects the possible values clap's surface exposes.
///
/// A value-taking boolean advertises its two literals, matching the generated
/// parser's optional-value form. A switch takes no value, so it has none.
fn clap_possible_values(
    decl: &ResolvedClapArg,
    context: &FieldContext<'_>,
    krate: &TokenStream,
) -> TokenStream {
    if !decl.takes_value || decl.has_custom_value_parser {
        return quote! { vec![] };
    }
    if matches!(context.value_type, Some(ValueTypeModel::Bool)) {
        return quote! { vec![String::from("true"), String::from("false")] };
    }
    if context.attrs.doc.value_type.is_some() {
        let values = build_possible_values(context.value_type);
        return quote! { vec![#(#values),*] };
    }
    parser_choices(decl, &context.field.ty, krate)
}

/// Probe only visible named arguments whose scalar parser clap can infer.
fn parser_choices(decl: &ResolvedClapArg, ty: &syn::Type, krate: &TokenStream) -> TokenStream {
    let has_flag = decl.long.is_some() || decl.short.is_some();
    if decl.hide_possible_values || !has_flag {
        return quote! { vec![] };
    }
    let Some(leaf) = super::value_types::parser_leaf(ty) else {
        return quote! { vec![] };
    };
    quote! {
        #krate::__private::visible_canonical_values(
            &::core::convert::Into::<#krate::__private::clap::builder::ValueParser>::into(
                #krate::__private::clap::value_parser!(#leaf)
            )
        )
    }
}

/// Emits metadata for a field described by the generated configuration parser.
fn generated_tokens(
    meta: &CliFieldMetadata,
    context: &FieldContext<'_>,
    krate: &TokenStream,
) -> TokenStream {
    let long = option_string_tokens(meta.long.as_deref());
    let short = option_char_tokens(meta.short);
    let multiple = is_multi_value(&context.field.ty);
    let possible_values = build_possible_values(context.value_type);
    let hide_in_help = context.attrs.doc.cli_hide_in_help;

    // Boolean flags accept an optional `=<BOOL>` value. Report the value
    // placeholder and allowed literals so renderers can print the
    // `--flag[=<BOOL>]` form rather than an unexplained bare switch. Every
    // other option takes a required value, so only boolean flags mark their
    // value as optional.
    let (value_name, value_optional, resolved_possible_values) = if meta.is_bool {
        (
            option_string_tokens(Some("BOOL")),
            quote! { true },
            vec![
                quote! { String::from("true") },
                quote! { String::from("false") },
            ],
        )
    } else {
        (
            option_string_tokens(context.attrs.doc.cli_value_name.as_deref()),
            quote! { false },
            possible_values,
        )
    };

    quote! {
        Some(#krate::docs::CliMetadata {
            long: #long,
            short: #short,
            value_name: #value_name,
            multiple: #multiple,
            takes_value: true,
            value_optional: #value_optional,
            possible_values: vec![ #( #resolved_possible_values ),* ],
            hide_in_help: #hide_in_help,
            positional: None,
        })
    }
}

/// Reports whether a field carries a clap declaration the parser could not
/// model.
///
/// A flattened container also has no field-local declaration, but the caller
/// handles it first: [`build_cli_tokens`] publishes no CLI metadata for a
/// container whose descendants it cannot expand.
fn has_unreadable_declaration(field: &syn::Field) -> syn::Result<bool> {
    let declared = field.attrs.iter().any(is_clap_attribute);
    Ok(declared && !clap_field_is_flattened(field)?)
}

#[cfg(test)]
mod tests {
    //! Unit tests for the CLI metadata fallbacks.

    use super::*;
    use crate::derive::parse::{ClapRenameAll, parse_field_attrs};
    use proc_macro2::TokenStream;

    /// Builds a field context from a field declaration.
    fn context<'a>(
        field: &'a syn::Field,
        attrs: &'a crate::derive::parse::FieldAttrs,
    ) -> FieldContext<'a> {
        FieldContext {
            name: field.ident.as_ref().expect("named field"),
            field_name: "shared",
            field,
            attrs,
            value_type: None,
        }
    }

    /// A flattened container publishes no CLI metadata of its own.
    #[test]
    fn a_flattened_container_has_no_cli_metadata() {
        let field: syn::Field = syn::parse_quote! {
            #[command(flatten)]
            shared: Shared
        };
        let attrs = parse_field_attrs(&field, ClapRenameAll::default())
            .expect("the field attributes should parse");
        let krate: TokenStream = quote! { ortho_config };
        let tokens = build_cli_tokens(&context(&field, &attrs), None, None, &krate)
            .expect("the CLI metadata should build");
        assert_eq!(
            tokens.to_string(),
            "None",
            "a flattened container must not advertise a generated flag"
        );
    }
}
