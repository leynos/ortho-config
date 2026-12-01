//! Tests for the `cli_long` and `cli_short` spelling opt-outs in the CLI builder.
//!
//! A disabled spelling is neither validated, reserved, nor emitted, so the
//! generated parser and the documentation metadata describe only the flags
//! that exist. These cases complement the parser-level suite in
//! `derive::parse::tests::cli_spellings` by exercising the resolver outputs.

use super::build_cli_struct_fields;
use super::cli_flags::resolve_short_flag;
use crate::derive::parse::{FieldAttrs, Spelling};
use anyhow::{Result, anyhow, ensure};
use std::collections::HashSet;

#[test]
fn a_disabled_short_resolves_to_none() -> Result<()> {
    let name: syn::Ident = syn::parse_quote!(field);
    let attrs = FieldAttrs {
        cli_short: Spelling::Disabled,
        ..FieldAttrs::default()
    };
    let mut used = HashSet::new();
    let resolved = resolve_short_flag(&name, &attrs, &mut used).map_err(|err| anyhow!(err))?;
    ensure!(
        resolved.is_none(),
        "a disabled short must resolve to None, got {resolved:?}"
    );
    ensure!(
        used.is_empty(),
        "a disabled short must not be reserved, got {used:?}"
    );
    Ok(())
}

/// Renders the generated field tokens for a single-field struct.
fn generated_fields(source: &str) -> Result<Vec<String>> {
    let input: syn::DeriveInput = syn::parse_str(source).map_err(|err| anyhow!(err))?;
    let (_, fields, _, field_attrs) = crate::derive::parse::parse_input(&input)?;
    let tokens = build_cli_struct_fields(&fields, &field_attrs)?;
    Ok(tokens
        .fields
        .iter()
        .map(std::string::ToString::to_string)
        .collect())
}

#[test]
fn a_disabled_short_emits_no_short_fragment() -> Result<()> {
    let fields =
        generated_fields("struct Demo { #[ortho_config(cli_short = false)] endpoint: String }")?;
    let rendered = fields
        .first()
        .ok_or_else(|| anyhow!("expected one generated field"))?;
    ensure!(
        rendered.contains("long = \"endpoint\""),
        "a short-only opt-out must keep the long flag: {rendered}"
    );
    ensure!(
        !rendered.contains("short ="),
        "a disabled short must not emit a short fragment: {rendered}"
    );
    Ok(())
}

#[test]
fn a_disabled_long_emits_no_long_fragment() -> Result<()> {
    let fields = generated_fields("struct Demo { #[ortho_config(cli_long = false)] quiet: bool }")?;
    let rendered = fields
        .first()
        .ok_or_else(|| anyhow!("expected one generated field"))?;
    ensure!(
        rendered.contains("short = 'q'"),
        "a long-only opt-out must keep the derived short flag: {rendered}"
    );
    ensure!(
        !rendered.contains("long ="),
        "a disabled long must not emit a long fragment: {rendered}"
    );
    ensure!(
        rendered.contains("value_name = \"BOOL\""),
        "a short-only boolean keeps its optional-value settings: {rendered}"
    );
    ensure!(
        rendered.contains("num_args = 0 ..= 1"),
        "a short-only boolean keeps its optional arity: {rendered}"
    );
    Ok(())
}

#[test]
fn a_disabled_short_does_not_consume_its_letter() -> Result<()> {
    // `endpoint` would derive `e`. The second field must be free to use it.
    let input: syn::DeriveInput = syn::parse_quote! {
        struct Demo {
            #[ortho_config(cli_short = false)]
            endpoint: String,
            enabled: bool,
        }
    };
    let (_, fields, _, field_attrs) = crate::derive::parse::parse_input(&input)?;
    let tokens = build_cli_struct_fields(&fields, &field_attrs)?;
    ensure!(
        tokens.used_shorts.contains(&'e'),
        "the second field should derive 'e', which the first field withheld"
    );
    ensure!(
        tokens.used_shorts.len() == 1,
        "only one short should be reserved, got {:?}",
        tokens.used_shorts
    );
    Ok(())
}

#[test]
fn a_disabled_short_accepts_a_reserved_letter_for_a_later_field() -> Result<()> {
    // `help` and `version` stay reserved; a disabled field must not make the
    // reservation meaningless by claiming a letter without using it.
    let input: syn::DeriveInput = syn::parse_quote! {
        struct Demo {
            #[ortho_config(cli_short = false)]
            host: String,
            #[ortho_config(cli_short = 'x')]
            extra: String,
        }
    };
    let (_, fields, _, field_attrs) = crate::derive::parse::parse_input(&input)?;
    let tokens = build_cli_struct_fields(&fields, &field_attrs)?;
    ensure!(
        tokens.used_shorts == HashSet::from(['x']),
        "only the explicit short should be reserved, got {:?}",
        tokens.used_shorts
    );
    Ok(())
}

#[test]
fn a_disabled_long_does_not_reserve_its_name() -> Result<()> {
    let input: syn::DeriveInput = syn::parse_quote! {
        struct Demo {
            #[ortho_config(cli_long = false)]
            alpha: String,
            #[ortho_config(cli_long = "alpha")]
            beta: String,
        }
    };
    let (_, fields, _, field_attrs) = crate::derive::parse::parse_input(&input)?;
    let tokens = build_cli_struct_fields(&fields, &field_attrs)?;
    ensure!(
        tokens.used_longs.contains("alpha"),
        "the second field should claim the withheld long name"
    );
    Ok(())
}

#[test]
fn both_disabled_emits_no_field_and_no_metadata() -> Result<()> {
    let input: syn::DeriveInput = syn::parse_quote! {
        struct Demo {
            #[ortho_config(cli_long = false, cli_short = false)]
            workers: Vec<String>,
            value: u32,
        }
    };
    let (_, fields, _, field_attrs) = crate::derive::parse::parse_input(&input)?;
    let cli = build_cli_struct_fields(&fields, &field_attrs)?;
    ensure!(
        cli.fields.len() == 1,
        "the both-disabled field must not reach the parser, got {} fields",
        cli.fields.len()
    );
    let metadata = crate::derive::build::build_cli_field_metadata(&fields, &field_attrs)?;
    ensure!(
        metadata.len() == 1,
        "the both-disabled field must not reach the docs metadata, got {} entries",
        metadata.len()
    );
    ensure!(
        metadata
            .first()
            .is_some_and(|entry| entry.field_name == "value"),
        "the remaining metadata should describe the ordinary field"
    );
    ensure!(
        metadata
            .first()
            .is_some_and(|entry| entry.long.as_deref() == Some("value")),
        "the ordinary field keeps its derived long"
    );
    Ok(())
}

#[test]
fn a_short_only_field_reports_no_long_in_metadata() -> Result<()> {
    let input: syn::DeriveInput = syn::parse_quote! {
        struct Demo {
            #[ortho_config(cli_long = false)]
            quiet: bool,
        }
    };
    let (_, fields, _, field_attrs) = crate::derive::parse::parse_input(&input)?;
    let metadata = crate::derive::build::build_cli_field_metadata(&fields, &field_attrs)?;
    let entry = metadata
        .first()
        .ok_or_else(|| anyhow!("expected one metadata entry"))?;
    ensure!(
        entry.long.is_none(),
        "a disabled long must report None, got {:?}",
        entry.long
    );
    ensure!(
        entry.short == Some('q'),
        "the short should still be derived, got {:?}",
        entry.short
    );
    Ok(())
}

/// A skipped field never reaches the sparse CLI layer's field list.
///
/// The generated loader asks clap for the value source of every field it
/// lists. A field the parser does not carry has no such source, so listing it
/// would name an argument that does not exist. `parse_field_attrs` normalises a
/// both-spellings-disabled field to `skip_cli`, and the layer's field list only
/// carries parsed option fields.
#[test]
fn a_spellingless_field_is_not_listed_for_the_cli_layer() -> Result<()> {
    let input: syn::DeriveInput = syn::parse_quote! {
        struct Demo {
            #[ortho_config(cli_long = false, cli_short = false, cli_default_as_absent)]
            workers: Vec<String>,
            #[ortho_config(cli_default_as_absent)]
            retries: u32,
        }
    };
    let (_, fields, struct_attrs, field_attrs) = crate::derive::parse::parse_input(&input)?;
    let built = crate::derive::build::cli_tokens::build_cli_struct_tokens(
        &fields,
        &field_attrs,
        &struct_attrs,
        crate::derive::parse::SerdeRenameRules {
            serialize: None,
            deserialize: None,
        },
    )?;
    let listed: Vec<String> = built
        .field_info
        .iter()
        .map(|info| info.field_name.clone())
        .collect();
    ensure!(
        !listed.iter().any(|name| name == "workers"),
        "the skipped field must not be listed, got {listed:?}"
    );
    ensure!(
        listed.iter().any(|name| name == "retries"),
        "the parsed field must still be listed, got {listed:?}"
    );
    Ok(())
}
