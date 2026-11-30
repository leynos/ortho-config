//! CLI struct token construction for the `OrthoConfig` derive macro.
//!
//! Assembles the generated CLI struct fields, conditionally adding a
//! `config_path` flag when the user's struct does not define one.

use crate::CliFieldInfo;
use crate::derive::build::{
    CliFieldMetadata, build_cli_field_metadata, build_cli_struct_fields, build_config_flag_field,
    effective_config_cli_long,
};
use crate::derive::parse::{
    SerdeRenameRules, clap_arg_id_or_field_name, clap_member_name, serde_deserialized_field_key,
    serde_serialized_field_key,
};

use super::profile_flag::{ProfileFlagBuildInputs, build_profile_flag_field};

/// Result of building CLI struct tokens.
pub(crate) struct CliStructBuildResult {
    /// The generated CLI struct fields.
    pub fields: Vec<proc_macro2::TokenStream>,
    /// Metadata for each field used in `CliValueExtractor` generation.
    ///
    /// This is derived from the input configuration struct fields only (not any
    /// generated CLI-only fields).
    pub field_info: Vec<CliFieldInfo>,
    /// Metadata for each field used in documentation generation.
    pub metadata: Vec<CliFieldMetadata>,
}

/// Construct a [`CliFieldInfo`] record for a single struct field.
fn build_cli_field_info(
    field: &syn::Field,
    attrs: &crate::derive::parse::FieldAttrs,
    rename_rules: SerdeRenameRules,
) -> syn::Result<CliFieldInfo> {
    // The arg id is resolved by the shared helper so `CliValueExtractor` looks
    // the field up under the same id the generated `clap` attribute declares,
    // including the `r#`-stripping fallback for raw identifiers.
    let field_name = clap_member_name(field)?;
    let arg_id = clap_arg_id_or_field_name(field)?;
    let serialized_key = serde_serialized_field_key(field, rename_rules.serialize)?;
    let deserialized_key = serde_deserialized_field_key(field, rename_rules.deserialize)?;
    Ok(CliFieldInfo {
        field_name,
        serialized_key,
        deserialized_key,
        arg_id,
        is_default_as_absent: attrs.cli_default_as_absent,
    })
}

/// Build CLI struct field tokens, conditionally adding a generated
/// `config_path` field.
///
/// If no user-defined `config_path` field exists, generates a config flag field
/// based on discovery attributes from `struct_attrs`.
///
/// # Arguments
///
/// - `fields`: Struct fields used to generate CLI tokens.
/// - `field_attrs`: Per-field attributes controlling CLI generation.
/// - `struct_attrs`: Struct-level attributes including discovery settings.
/// - `serde_rename_rules`: Container-level Serde naming rules per direction.
///
/// # Errors
///
/// Returns an error if CLI flag collisions are detected.
pub(crate) fn build_cli_struct_tokens(
    fields: &[syn::Field],
    field_attrs: &[crate::derive::parse::FieldAttrs],
    struct_attrs: &crate::derive::parse::StructAttrs,
    serde_rename_rules: SerdeRenameRules,
) -> syn::Result<CliStructBuildResult> {
    let mut cli_struct = build_cli_struct_fields(fields, field_attrs)?;
    if !cli_struct.field_names.contains("config_path") {
        let config_field = build_config_flag_field(
            struct_attrs,
            &cli_struct.used_shorts,
            &cli_struct.used_longs,
            &cli_struct.field_names,
        )?;
        // Claim the effective long before the profile flag is built so an
        // opted-in struct whose `config_cli_long` is `profile` is rejected at
        // compile time rather than emitted as duplicate `--profile` options.
        cli_struct
            .used_longs
            .insert(effective_config_cli_long(struct_attrs));
        cli_struct.fields.push(config_field);
    }
    if let Some(profile_field) = build_profile_flag_field(
        struct_attrs,
        ProfileFlagBuildInputs {
            fields,
            field_attrs,
            serde_rename_all: serde_rename_rules.serialize,
            used_longs: &cli_struct.used_longs,
            field_names: &cli_struct.field_names,
        },
    )? {
        cli_struct.fields.push(profile_field);
        cli_struct.used_longs.insert(String::from("profile"));
        cli_struct.field_names.insert(String::from("profile"));
    }

    let metadata = build_cli_field_metadata(fields, field_attrs)?;

    let field_info: Vec<CliFieldInfo> = fields
        .iter()
        .zip(field_attrs)
        .filter(|(_, attrs)| attrs.cli.is_option())
        .map(|(field, attrs)| build_cli_field_info(field, attrs, serde_rename_rules))
        .collect::<syn::Result<Vec<_>>>()?;
    let has_generated_config_selector = !cli_struct.field_names.contains("config_path");
    reject_config_path_arg_id_collision(
        fields,
        field_attrs,
        &field_info,
        has_generated_config_selector,
    )?;

    Ok(CliStructBuildResult {
        fields: cli_struct.fields,
        field_info,
        metadata,
    })
}

/// Reject a field whose clap argument ID collides with the generated selector.
///
/// The generated `config_path` selector registers that ID only when the struct
/// does not declare a `config_path` field of its own. The reservation check
/// compares Rust member names, so an explicit `#[arg(id = "config_path")]` on
/// another field would otherwise produce two arguments with one ID when the
/// selector is generated. Clap trips a debug assertion on that, and release
/// builds can return the wrong value for either argument.
fn reject_config_path_arg_id_collision(
    fields: &[syn::Field],
    field_attrs: &[crate::derive::parse::FieldAttrs],
    info: &[CliFieldInfo],
    has_generated_config_selector: bool,
) -> syn::Result<()> {
    if !has_generated_config_selector {
        return Ok(());
    }
    let option_fields = fields
        .iter()
        .zip(field_attrs)
        .filter(|(_, attrs)| attrs.cli.is_option());
    for ((field, _), entry) in option_fields.zip(info) {
        if entry.arg_id == "config_path" && entry.field_name != "config_path" {
            return Err(syn::Error::new_spanned(
                field,
                "this field's clap argument id `config_path` is already claimed by the \
                 generated configuration-path selector; choose a different id",
            ));
        }
    }
    Ok(())
}
