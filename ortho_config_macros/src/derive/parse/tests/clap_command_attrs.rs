//! Tests for the clap container-helper predicate.
//!
//! The clap surface is only documented from declarations when the derive can
//! prove the container is built by `clap_derive`, so every container helper
//! must be recognised.

use anyhow::{Result, ensure};
use syn::parse_quote;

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
