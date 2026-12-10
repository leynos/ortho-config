//! Tests for the clap container-helper predicate.
//!
//! The clap surface is only documented from declarations when the derive can
//! prove the container is built by `clap_derive`, so every container helper
//! must be recognised.

use anyhow::{Result, ensure};
use syn::parse_quote;

use crate::derive::parse::{ClapTrailingVarArg, clap_trailing_var_arg};

/// A `group` helper is container evidence in the same way `command` is.
#[test]
fn a_group_attribute_is_a_clap_container_helper() -> Result<()> {
    let group: syn::Attribute = parse_quote!(#[group(required = true)]);
    ensure!(
        crate::derive::parse::is_clap_command_attribute(&group),
        "a group helper proves the container is built by clap_derive"
    );
    let command: syn::Attribute = parse_quote!(#[command(name = "demo")]);
    ensure!(
        crate::derive::parse::is_clap_command_attribute(&command),
        "a command helper remains container evidence"
    );
    let unrelated: syn::Attribute = parse_quote!(#[serde(default)]);
    ensure!(
        !crate::derive::parse::is_clap_command_attribute(&unrelated),
        "an unrelated attribute is not container evidence"
    );
    Ok(())
}

/// A literal, bare, disabled, or expression setting keeps its form.
#[test]
fn a_trailing_var_arg_setting_is_recorded_as_written() -> Result<()> {
    let literal: Vec<syn::Attribute> = vec![parse_quote!(#[command(trailing_var_arg = true)])];
    ensure!(
        matches!(
            clap_trailing_var_arg(&literal)?,
            ClapTrailingVarArg::Literal(true)
        ),
        "a literal true should stay a literal setting"
    );
    let bare: Vec<syn::Attribute> = vec![parse_quote!(#[command(trailing_var_arg)])];
    ensure!(
        matches!(
            clap_trailing_var_arg(&bare)?,
            ClapTrailingVarArg::Literal(true)
        ),
        "a bare key is clap's enabled form"
    );
    let disabled: Vec<syn::Attribute> = vec![parse_quote!(#[command(trailing_var_arg = false)])];
    ensure!(
        matches!(
            clap_trailing_var_arg(&disabled)?,
            ClapTrailingVarArg::Literal(false)
        ),
        "a literal false should disable the setting"
    );
    let expression: Vec<syn::Attribute> = vec![parse_quote!(#[command(trailing_var_arg = GREEDY)])];
    ensure!(
        matches!(
            clap_trailing_var_arg(&expression)?,
            ClapTrailingVarArg::Expression(_)
        ),
        "an expression should be preserved for the generated metadata"
    );
    Ok(())
}

/// The last declared setting wins, matching clap's builder order.
#[test]
fn a_later_trailing_var_arg_setting_wins() -> Result<()> {
    let attrs: Vec<syn::Attribute> = vec![
        parse_quote!(#[command(trailing_var_arg = true)]),
        parse_quote!(#[command(trailing_var_arg = false)]),
    ];
    ensure!(
        matches!(
            clap_trailing_var_arg(&attrs)?,
            ClapTrailingVarArg::Literal(false)
        ),
        "the later setting should override the earlier one"
    );
    Ok(())
}
