//! Input parsing for the `OrthoConfig` derive macro.
//!
//! This module gathers the struct identifier, fields, and relevant attribute
//! metadata in one pass so macro expansion can fail fast with useful errors.

use syn::{Data, DeriveInput, Fields};

use super::{
    FieldAttrs, StructAttrs, clap_rename_all, option_inner, parse_field_attrs,
    parse_schema_field_attrs, parse_struct_attrs,
    FieldAttrs, StructAttrs, option_inner, parse_field_attrs, parse_struct_attrs,
    serde_field_is_flattened, vec_inner,
};


//! Input parsing for the `OrthoConfig` derive macro.
//!
//! This module gathers the struct identifier, fields, and relevant attribute
//! metadata in one pass so macro expansion can fail fast with useful errors.
};

/// Gathers information from the user-provided struct.
///
/// The helper collects the struct identifier, its fields, and all
/// attribute metadata in one pass. Returning these components together
/// keeps the `derive` implementation simple and validates invalid input
/// eagerly so expansion can fail fast.
///
/// The returned tuple contains:
/// - `ident`: the struct identifier
/// - `fields`: the struct's fields
/// - `struct_attrs`: parsed struct-level attributes
/// - `field_attrs`: parsed field-level attributes
pub(crate) fn parse_input(
    input: &DeriveInput,
) -> Result<(syn::Ident, Vec<syn::Field>, StructAttrs, Vec<FieldAttrs>), syn::Error> {
    let ident = input.ident.clone();
    let mut struct_attrs = parse_struct_attrs(&input.attrs)?;
    struct_attrs.clap_rename_all = clap_rename_all(&input.attrs)?;
    let fields = named_fields(input)?;
    let field_attrs = fields
        .iter()
        .map(|field| parse_field_attrs(field, struct_attrs.clap_rename_all))
        .collect::<Result<Vec<_>, _>>()?;
    validate_project_root_field(&fields, &field_attrs, &struct_attrs)?;
    Ok((ident, fields, struct_attrs, field_attrs))
}

/// Gathers the inputs of a schema-only derive.
///
/// The schema-only expansion emits no CLI metadata, so its field attributes
/// skip the clap declaration parser. Everything else matches [`parse_input`].
pub(crate) fn parse_schema_input(
    input: &DeriveInput,
) -> Result<(syn::Ident, Vec<syn::Field>, StructAttrs, Vec<FieldAttrs>), syn::Error> {
    let ident = input.ident.clone();
    let mut struct_attrs = parse_struct_attrs(&input.attrs)?;
    struct_attrs.clap_rename_all = clap_rename_all(&input.attrs)?;
    let fields = named_fields(input)?;
    let field_attrs = fields
        .iter()
        .map(|field| parse_schema_field_attrs(field, struct_attrs.clap_rename_all))
        .collect::<Result<Vec<_>, _>>()?;
    validate_project_root_field(&fields, &field_attrs, &struct_attrs)?;
    Ok((ident, fields, struct_attrs, field_attrs))
}

/// Rejects `#[serde(flatten)]` where the derive would generate a layer key.
///
/// A flattened field has no key of its own: Serde reads its children from the
/// enclosing object. That is compatible with the required-value schema, where
/// the field is only inspected (or explicitly composed with `nested`), but not
/// with a generated layer that must name one CLI option, default value, or
/// collection entry. Those cases would emit a key the final type never reads,
/// so they are rejected at the derive site instead.
///
/// # Examples
///
/// A flattened child marked `#[ortho_config(skip_cli, nested)]` with no default
/// or merge strategy is accepted. The same field without `skip_cli` is
/// rejected because the generated CLI would parse the whole child as one
/// argument.
pub(crate) fn reject_incompatible_flatten(
    fields: &[syn::Field],
    field_attrs: &[FieldAttrs],
) -> syn::Result<()> {
    for (field, attrs) in fields.iter().zip(field_attrs) {
        if !serde_field_is_flattened(&field.attrs)? {
            continue;
        }
        let Some((reason, remedy)) = flatten_conflict(field, attrs) else {
            continue;
        };
        let name = field
            .ident
            .as_ref()
            .map_or_else(String::new, ToString::to_string);
        return Err(syn::Error::new_spanned(
            field,
            format!(
                "`#[serde(flatten)]` is unsupported on field `{name}` because {reason}; {remedy}"
            ),
        ));
    }
    Ok(())
}

/// Names why a generated layer cannot represent a flattened field and the
/// remedy for that reason, if any.
fn flatten_conflict(
    field: &syn::Field,
    attrs: &FieldAttrs,
) -> Option<(&'static str, &'static str)> {
    if attrs.cli.is_option() {
        Some((
            "the generated CLI would parse it as a single argument",
            "add `#[ortho_config(skip_cli)]`",
        ))
    } else if attrs.default.is_some() || attrs.inferred_clap_default.is_some() {
        Some((
            "its default would be layered under a key the configuration never reads",
            "remove the declared or inferred default",
        ))
    } else if attrs.merge_strategy.is_some() {
        // `skip_cli` cannot exclude a collection from collection processing,
        // so removing the strategy would only select the implicit `Vec`
        // append rule and fail again. The field shape itself must change.
        Some((
            "a collection merge strategy needs one collection key",
            "remove `#[serde(flatten)]` or use a field type with a single configuration key",
        ))
    } else if vec_inner(&field.ty).is_some() {
        // `Vec` fields append by default even without an explicit strategy.
        Some((
            "a Vec field is accumulated under a single collection key",
            "remove `#[serde(flatten)]` or use a non-collection field",
        ))
    } else {
        None
    }
}


/// Rejects a `config_path` field that disabled both CLI spellings.
///
/// Only the root `OrthoConfig` derive generates discovery, and that discovery
/// reads the parsed `config_path` argument unconditionally. A field the
/// generated parser does not carry would produce member access on a struct that
/// has no such field, so the root reports the conflict here rather than
/// emitting code that cannot compile.
///
/// The check lives outside [`parse_field_attrs`] because the field parser is
/// shared with `RequiredConfigSchema`, which generates no parser, loader, or
/// discovery code and therefore has nothing to conflict with. The disabled
/// spellings survive normalization, so the shape is still recognisable after
/// the field has become configuration-only.
///
/// # Examples
///
/// ```rust,ignore
/// // A root struct whose `config_path` disables both spellings is refused.
/// let err = reject_spellingless_config_path(&fields, &field_attrs).unwrap_err();
/// assert!(err.to_string().contains("cannot disable both CLI spellings"));
/// ```
pub(crate) fn reject_spellingless_config_path(
    fields: &[syn::Field],
    attrs: &[FieldAttrs],
) -> syn::Result<()> {
    fields
        .iter()
        .zip(attrs)
        .find(|(field, field_attrs)| {
            field_attrs.disables_both_spellings()
                && field
                    .ident
                    .as_ref()
                    .is_some_and(|ident| ident == "config_path")
        })
        .map_or(Ok(()), |(field, _)| {
            Err(syn::Error::new_spanned(
                field,
                "`config_path` cannot disable both CLI spellings: the generated discovery reads \
                 the parsed `config_path` argument unconditionally, so at least one spelling \
                 must remain",
            ))
        })
}

/// Returns the struct's named fields, rejecting enums, unions and tuple structs.
fn named_fields(input: &DeriveInput) -> Result<Vec<syn::Field>, syn::Error> {
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new_spanned(
            input.ident.clone(),
            "OrthoConfig can only be derived for structs",
        ));
    };
    let Fields::Named(named) = &data.fields else {
        return Err(syn::Error::new_spanned(
            data.struct_token,
            "OrthoConfig requires named fields",
        ));
    };
    Ok(named.named.iter().cloned().collect())
}

/// Accepts a path type whose final segment is `PathBuf`, including qualified paths.
///
/// # Examples
///
/// `std::path::PathBuf` is accepted because its final path segment is
/// `PathBuf`; `Path` is rejected.
fn is_path_buf(ty: &syn::Type) -> bool {
    let syn::Type::Path(path) = ty else {
        return false;
    };
    path.path
        .segments
        .last()
        .is_some_and(|segment| segment.ident == "PathBuf")
}

/// Checks that a configured project-root selector names a usable CLI path field.
///
/// Missing, skipped, or non-path fields are rejected at the derive site so the
/// generated discovery code never has to guess which field supplies the root.
///
/// # Examples
///
/// A configured `root: PathBuf` field that remains available to the CLI is
/// accepted; a `root: String` field produces a derive diagnostic.
fn validate_project_root_field(
    fields: &[syn::Field],
    attrs: &[FieldAttrs],
    struct_attrs: &StructAttrs,
) -> syn::Result<()> {
    let Some(discovery) = &struct_attrs.discovery else {
        return Ok(());
    };
    let Some(name) = &discovery.project_root_from else {
        return Ok(());
    };
    let Some((field, field_attrs)) = fields
        .iter()
        .zip(attrs)
        .find(|(field, _)| field.ident.as_ref().is_some_and(|ident| ident == name))
    else {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            format!("`project_root_from` must name a CLI PathBuf field; `{name}` was not found"),
        ));
    };
    let valid_type = is_path_buf(&field.ty) || option_inner(&field.ty).is_some_and(is_path_buf);
    if field_attrs.cli.is_skipped() || !valid_type {
        // Both opt-out spellings normalize into `skip_cli`, so the message
        // names that equivalence: an author who disabled the spellings needs
        // to know why the field no longer qualifies as a root selector.
        return Err(syn::Error::new_spanned(
            field,
            "`project_root_from` must name a `PathBuf` or `Option<PathBuf>` CLI field that is \
             neither `skip_cli` nor stripped of both CLI spellings",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Unit coverage for the flatten classifier branches.

    use super::{flatten_conflict, parse_field_attrs};

    /// A flattened map with an explicit strategy names a workable remedy.
    #[test]
    fn explicit_collection_strategy_remedy_changes_the_field_shape() {
        let field: syn::Field = syn::parse_quote! {
            #[serde(flatten)]
            #[ortho_config(skip_cli, merge_strategy = "replace")]
            rules: std::collections::BTreeMap<String, u32>
        };
        let attrs = parse_field_attrs(&field).expect("the field attributes should parse");
        let (reason, remedy) = flatten_conflict(&field, &attrs).expect("the field is rejected");
        assert!(
            reason.contains("collection merge strategy"),
            "expected the collection reason, got {reason}"
        );
        assert!(
            remedy.contains("remove `#[serde(flatten)]`"),
            "expected a workable remedy, got {remedy}"
        );
    }

    /// A flattened vector is rejected through the implicit-append branch.
    #[test]
    fn implicit_vec_append_remedy_changes_the_field_shape() {
        let field: syn::Field = syn::parse_quote! {
            #[serde(flatten)]
            #[ortho_config(skip_cli)]
            values: Vec<String>
        };
        let attrs = parse_field_attrs(&field).expect("the field attributes should parse");
        let (reason, remedy) = flatten_conflict(&field, &attrs).expect("the field is rejected");
        assert!(
            reason.contains("Vec field"),
            "expected the implicit-append reason, got {reason}"
        );
        assert!(
            remedy.contains("non-collection field"),
            "expected a non-collection remedy, got {remedy}"
        );
    }

    /// An inferred Clap default is rejected after `skip_cli` removes the option.
    #[test]
    fn inferred_clap_default_reaches_the_default_branch() {
        let field: syn::Field = syn::parse_quote! {
            #[serde(flatten)]
            #[ortho_config(skip_cli, cli_default_as_absent)]
            #[arg(default_value_t = 3)]
            extra: Extra
        };
        let attrs = parse_field_attrs(&field).expect("the field attributes should parse");
        assert!(
            attrs.inferred_clap_default.is_some(),
            "the parsed clap attribute should infer a default"
        );
        let (reason, remedy) = flatten_conflict(&field, &attrs).expect("the field is rejected");
        assert!(
            reason.contains("default would be layered"),
            "expected the default reason, got {reason}"
        );
        assert!(
            remedy.contains("inferred default"),
            "expected the inferred-default remedy, got {remedy}"
        );
    }
}
