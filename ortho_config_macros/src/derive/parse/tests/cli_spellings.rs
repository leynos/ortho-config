//! Tests for the `cli_long` and `cli_short` spelling opt-outs.
//!
//! The opt-out spelling is `false`. The three states carried by `FieldAttrs`
//! are "derive" (the key is absent), "explicit" (a literal), and "disabled"
//! (`false`). A field that disables both spellings becomes configuration-only
//! through the existing `skip_cli` path, so every consumer downstream of
//! parsing sees one shape rather than two.

use super::super::*;
use anyhow::{Result, anyhow, ensure};
use rstest::rstest;
use syn::{DeriveInput, parse_quote};

/// Parses a single-field struct and returns the field attributes.
fn parse_one(input: &DeriveInput) -> Result<FieldAttrs> {
    let (_, _fields, _struct_attrs, mut field_attrs) =
        parse_input(input).map_err(|err| anyhow!(err))?;
    ensure!(
        field_attrs.len() == 1,
        "expected exactly one parsed field, got {}",
        field_attrs.len()
    );
    field_attrs
        .pop()
        .ok_or_else(|| anyhow!("missing parsed field attributes"))
}

/// Parses a struct expected to be rejected and returns the diagnostic text.
fn parse_error(input: &DeriveInput) -> Result<String> {
    match parse_input(input) {
        Ok(_) => Err(anyhow!("expected the derive input to be rejected")),
        Err(err) => Ok(err.to_string()),
    }
}

#[rstest]
#[case::flat_long(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli_long = false)]
            field: String,
        }
    },
    Spelling::Disabled,
    Spelling::Derive
)]
#[case::nested_long(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli(long = false))]
            field: String,
        }
    },
    Spelling::Disabled,
    Spelling::Derive
)]
#[case::flat_short(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli_short = false)]
            field: String,
        }
    },
    Spelling::Derive,
    Spelling::Disabled
)]
#[case::nested_short(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli(short = false))]
            field: String,
        }
    },
    Spelling::Derive,
    Spelling::Disabled
)]
fn disables_one_spelling(
    #[case] input: DeriveInput,
    #[case] expected_long: Spelling<String>,
    #[case] expected_short: Spelling<char>,
) -> Result<()> {
    let attrs = parse_one(&input)?;
    ensure!(
        attrs.cli_long == expected_long,
        "long mismatch: expected {expected_long:?}, got {:?}",
        attrs.cli_long
    );
    ensure!(
        attrs.cli_short == expected_short,
        "short mismatch: expected {expected_short:?}, got {:?}",
        attrs.cli_short
    );
    ensure!(
        attrs.cli == CliFieldMode::Option,
        "a field with one spelling left still carries a CLI option"
    );
    Ok(())
}

#[rstest]
#[case::flat_long(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli_long = true)]
            field: String,
        }
    },
    "cli_long must be a string literal or `false`; omit the key to derive the spelling"
)]
#[case::nested_long(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli(long = true))]
            field: String,
        }
    },
    "long must be a string literal or `false`; omit the key to derive the spelling"
)]
#[case::flat_short(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli_short = true)]
            field: String,
        }
    },
    "cli_short must be a character literal or `false`; omit the key to derive the spelling"
)]
#[case::nested_short(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli(short = true))]
            field: String,
        }
    },
    "short must be a character literal or `false`; omit the key to derive the spelling"
)]
fn rejects_true_with_derivation_guidance(
    #[case] input: DeriveInput,
    #[case] expected: &str,
) -> Result<()> {
    let message = parse_error(&input)?;
    ensure!(
        message == expected,
        "unexpected diagnostic: expected {expected:?}, got {message:?}"
    );
    Ok(())
}

#[rstest]
#[case::flat_wrong_literal(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli_long = 5)]
            field: String,
        }
    },
    "cli_long must be a string literal or `false`"
)]
#[case::nested_wrong_literal(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli(short = "x"))]
            field: String,
        }
    },
    "short must be a character literal or `false`"
)]
fn reports_the_expected_literal_type(
    #[case] input: DeriveInput,
    #[case] expected_fragment: &str,
) -> Result<()> {
    let message = parse_error(&input)?;
    ensure!(
        message.contains(expected_fragment),
        "diagnostic {message:?} should mention {expected_fragment:?}"
    );
    Ok(())
}

#[rstest]
#[case::later_nested_wins(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli_long = "first", cli(long = "second"))]
            field: String,
        }
    },
    Spelling::Explicit(String::from("second")),
    Spelling::Derive
)]
#[case::later_flat_wins(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli(long = "first"), cli_long = "second")]
            field: String,
        }
    },
    Spelling::Explicit(String::from("second")),
    Spelling::Derive
)]
#[case::later_disable_wins(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli_long = "first", cli_long = false)]
            field: String,
        }
    },
    Spelling::Disabled,
    Spelling::Derive
)]
#[case::later_enable_wins_after_disable(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli(long = false), cli_long = "second")]
            field: String,
        }
    },
    Spelling::Explicit(String::from("second")),
    Spelling::Derive
)]
#[case::short_last_write_wins(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli_short = 'a', cli(short = false))]
            field: String,
        }
    },
    Spelling::Derive,
    Spelling::Disabled
)]
fn keeps_the_last_write_across_mixed_forms(
    #[case] input: DeriveInput,
    #[case] expected_long: Spelling<String>,
    #[case] expected_short: Spelling<char>,
) -> Result<()> {
    let attrs = parse_one(&input)?;
    ensure!(
        attrs.cli_long == expected_long,
        "long mismatch: expected {expected_long:?}, got {:?}",
        attrs.cli_long
    );
    ensure!(
        attrs.cli_short == expected_short,
        "short mismatch: expected {expected_short:?}, got {:?}",
        attrs.cli_short
    );
    Ok(())
}

#[rstest]
#[case::flat(parse_quote! {
    struct Demo {
        #[ortho_config(cli_long = false, cli_short = false)]
        field: String,
    }
})]
#[case::nested(parse_quote! {
    struct Demo {
        #[ortho_config(cli(long = false, short = false))]
        field: String,
    }
})]
#[case::mixed_forms(parse_quote! {
    struct Demo {
        #[ortho_config(cli_long = false, cli(short = false))]
        field: String,
    }
})]
fn both_disabled_normalizes_to_skip_cli(#[case] input: DeriveInput) -> Result<()> {
    let attrs = parse_one(&input)?;
    ensure!(
        attrs.cli == CliFieldMode::Skipped,
        "both spellings disabled must take the skip_cli path, got {:?}",
        attrs.cli
    );
    ensure!(
        attrs.cli_long == Spelling::Disabled && attrs.cli_short == Spelling::Disabled,
        "the disabled values must survive normalization, got {:?}/{:?}",
        attrs.cli_long,
        attrs.cli_short
    );
    Ok(())
}

#[rstest]
#[case::misspelt_opt_out(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli(no_short))]
            field: String,
        }
    },
    "no_short"
)]
#[case::unknown_value(
    parse_quote! {
        struct Demo {
            #[ortho_config(cli(name = "value"))]
            field: String,
        }
    },
    "name"
)]
fn rejects_unknown_nested_cli_keys(#[case] input: DeriveInput, #[case] key: &str) -> Result<()> {
    let message = parse_error(&input)?;
    ensure!(
        message.contains(&format!("unknown cli attribute `{key}`")),
        "diagnostic {message:?} should name the unknown key {key:?}"
    );
    ensure!(
        message.contains("expected `long`, `short`, `value_name`, or `hide_in_help`"),
        "diagnostic {message:?} should list the accepted keys"
    );
    Ok(())
}

/// The shared field parser accepts a spellingless `config_path` type.
///
/// `RequiredConfigSchema` uses the same parser but generates no parser,
/// loader, or discovery code, so the shape conflicts with nothing there. Only
/// the root derive, which does generate discovery, refuses it.
#[test]
fn the_shared_parser_accepts_a_spellingless_config_path() -> Result<()> {
    let input: DeriveInput = parse_quote! {
        struct Nested {
            #[ortho_config(cli_long = false, cli_short = false)]
            config_path: Option<std::path::PathBuf>,
            value: u32,
        }
    };
    let (_, _, _, parsed) = parse_input(&input).map_err(|err| anyhow!(err))?;
    let attrs = parsed
        .first()
        .ok_or_else(|| anyhow!("expected parsed field attributes"))?;
    ensure!(
        attrs.cli.is_skipped(),
        "the field should still normalize into the configuration-only path"
    );
    ensure!(
        attrs.disables_both_spellings(),
        "the disabled values must survive normalization so a root can refuse them"
    );
    Ok(())
}

/// The root derive refuses the shape with a message naming discovery.
#[rstest]
#[case::disabled(parse_quote!(#[ortho_config(cli_long = false, cli_short = false)]), "cannot disable both CLI spellings")]
#[case::skipped(parse_quote!(#[ortho_config(skip_cli)]), "cannot use `skip_cli`")]
fn the_root_check_rejects_a_spellingless_config_path(
    #[case] attribute: syn::Attribute,
    #[case] expected: &str,
) -> Result<()> {
    let input: DeriveInput = parse_quote! {
        struct Root {
            #attribute
            config_path: Option<std::path::PathBuf>,
        }
    };
    let (_, fields, _, field_attrs) = parse_input(&input).map_err(|err| anyhow!(err))?;
    let err = reject_spellingless_config_path(&fields, &field_attrs)
        .err()
        .ok_or_else(|| anyhow!("expected the root check to refuse `config_path`"))?;
    ensure!(
        err.to_string().contains(expected),
        "unexpected diagnostic: {err}"
    );
    Ok(())
}

/// An ordinary spellingless field is accepted by the root check.
#[test]
fn the_root_check_allows_other_spellingless_fields() -> Result<()> {
    let input: DeriveInput = parse_quote! {
        struct Root {
            #[ortho_config(cli_long = false, cli_short = false)]
            workers: Vec<String>,
            value: u32,
        }
    };
    let (_, fields, _, field_attrs) = parse_input(&input).map_err(|err| anyhow!(err))?;
    reject_spellingless_config_path(&fields, &field_attrs).map_err(|err| anyhow!(err))?;
    Ok(())
}
