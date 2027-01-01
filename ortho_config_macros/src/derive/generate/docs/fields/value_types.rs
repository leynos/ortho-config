//! Value type inference and formatting for documentation metadata.

use proc_macro2::TokenStream;
use quote::quote;
use syn::Type;

use crate::derive::parse::{btree_map_inner, hash_map_inner, option_inner, vec_inner};

/// Finds the scalar parser without imposing bounds on arbitrary containers.
///
/// Unlike default inference, metadata can follow several collection layers
/// without constructing a value of the outer type.
pub(super) fn parser_leaf(ty: &Type) -> Option<&Type> {
    if let Some(inner) = option_inner(ty).or_else(|| vec_inner(ty)) {
        return parser_leaf(inner);
    }
    let Type::Path(path) = ty else {
        return None;
    };
    let last = path.path.segments.last()?;
    (last.ident != "bool" && last.arguments.is_empty()).then_some(ty)
}

/// Internal description of a field value for generated documentation metadata.
///
/// Container variants retain their inner value model, so nested lists and maps
/// preserve type information rather than flattening it to a display name.
#[derive(Clone)]
pub(super) enum ValueTypeModel {
    /// Text accepted as a string value.
    String,
    /// Fixed-width integer with explicit signedness.
    Integer {
        /// Number of bits in the integer representation.
        bits: u8,
        /// Whether the integer representation includes a sign bit.
        signed: bool,
    },
    /// Floating-point value whose representation width is recorded.
    Float {
        /// Number of bits in the floating-point representation.
        bits: u8,
    },
    /// Boolean value.
    Bool,
    /// Time span value.
    Duration,
    /// Filesystem path value.
    Path,
    /// IP address value; concrete IPv4 and IPv6 types share this category.
    IpAddr,
    /// Hostname value.
    Hostname,
    /// URL value.
    Url,
    /// Enumerated value with the accepted spellings in source order.
    Enum {
        /// Accepted spellings used both for display and CLI possible values.
        variants: Vec<String>,
    },
    /// Repeated values whose element type is described recursively.
    List {
        /// Model for each list element.
        of: Box<Self>,
    },
    /// Mapping values whose value type is described recursively.
    Map {
        /// Model for each mapped value; keys are not exposed by this metadata.
        of: Box<Self>,
    },
    /// Type outside the built-in vocabulary, retained by its display name.
    Custom {
        /// Identifier preserved for consumers to display as the value type.
        name: String,
    },
}

impl ValueTypeModel {
    /// Emits tokens that construct the corresponding public documentation type.
    ///
    /// `krate` is the resolved path to the consuming crate, which keeps macro
    /// expansion valid when that crate is renamed in its dependency manifest.
    fn tokens(&self, krate: &TokenStream) -> TokenStream {
        match self {
            Self::String => quote! { #krate::docs::ValueType::String },
            Self::Integer { bits, signed } => quote! {
                #krate::docs::ValueType::Integer { bits: #bits, signed: #signed }
            },
            Self::Float { bits } => quote! {
                #krate::docs::ValueType::Float { bits: #bits }
            },
            Self::Bool => quote! { #krate::docs::ValueType::Bool },
            Self::Duration => quote! { #krate::docs::ValueType::Duration },
            Self::Path => quote! { #krate::docs::ValueType::Path },
            Self::IpAddr => quote! { #krate::docs::ValueType::IpAddr },
            Self::Hostname => quote! { #krate::docs::ValueType::Hostname },
            Self::Url => quote! { #krate::docs::ValueType::Url },
            Self::Enum { variants } => {
                let values = variants
                    .iter()
                    .map(|value| {
                        let lit = syn::LitStr::new(value, proc_macro2::Span::call_site());
                        quote! { String::from(#lit) }
                    })
                    .collect::<Vec<_>>();
                quote! {
                    #krate::docs::ValueType::Enum { variants: vec![ #( #values ),* ] }
                }
            }
            Self::List { of } => {
                let inner = of.tokens(krate);
                quote! {
                    #krate::docs::ValueType::List { of: Box::new(#inner) }
                }
            }
            Self::Map { of } => {
                let inner = of.tokens(krate);
                quote! {
                    #krate::docs::ValueType::Map { of: Box::new(#inner) }
                }
            }
            Self::Custom { name } => {
                let lit = syn::LitStr::new(name, proc_macro2::Span::call_site());
                quote! {
                    #krate::docs::ValueType::Custom { name: String::from(#lit) }
                }
            }
        }
    }
}

/// Emits `None` for unknown types and `Some` with the recursively mapped type otherwise.
pub(super) fn value_type_tokens(value: Option<ValueTypeModel>, krate: &TokenStream) -> TokenStream {
    value.map_or_else(
        || quote! { None },
        |model| {
            let inner = model.tokens(krate);
            quote! { Some(#inner) }
        },
    )
}

/// Finds enum choices through list wrappers for CLI possible-value generation.
pub(super) fn enum_variants(value_type: &ValueTypeModel) -> Option<&Vec<String>> {
    match value_type {
        ValueTypeModel::Enum { variants } => Some(variants),
        ValueTypeModel::List { of } => enum_variants(of),
        _ => None,
    }
}

/// Parses the user override vocabulary into the model used by metadata generation.
///
/// Wrapper forms (`list`, `map`, and `enum`) are parsed before scalar aliases;
/// unrecognized names remain custom types so an override is never silently
/// discarded. Numeric names use the shared width and signedness table.
pub(super) fn parse_value_type_override(raw: &str) -> ValueTypeModel {
    let trimmed = raw.trim();
    if let Some(inner) = parse_wrapped(trimmed, "list") {
        return ValueTypeModel::List {
            of: Box::new(parse_value_type_override(inner)),
        };
    }
    if let Some(inner) = parse_wrapped(trimmed, "map") {
        return ValueTypeModel::Map {
            of: Box::new(parse_value_type_override(inner)),
        };
    }
    if let Some(inner) = parse_wrapped(trimmed, "enum") {
        let variants = split_list(inner);
        return ValueTypeModel::Enum { variants };
    }

    let lower = trimmed.to_ascii_lowercase();
    match lower.as_str() {
        "string" | "str" => ValueTypeModel::String,
        "bool" | "boolean" => ValueTypeModel::Bool,
        "duration" => ValueTypeModel::Duration,
        "path" | "pathbuf" => ValueTypeModel::Path,
        "ip" | "ipaddr" | "ipaddress" | "ipv4" | "ipv6" => ValueTypeModel::IpAddr,
        "hostname" | "host" => ValueTypeModel::Hostname,
        "url" | "uri" => ValueTypeModel::Url,
        "enum" => ValueTypeModel::Enum {
            variants: Vec::new(),
        },
        "usize" => ValueTypeModel::Custom {
            name: String::from("usize"),
        },
        "isize" => ValueTypeModel::Custom {
            name: String::from("isize"),
        },
        _ => parse_numeric_override(&lower).unwrap_or_else(|| ValueTypeModel::Custom {
            name: trimmed.to_owned(),
        }),
    }
}

/// Mapping from numeric type names to their value type representations.
///
/// Each entry is `(type_name, bits, signed)` where `signed` is:
/// - `Some(true)` for signed integers
/// - `Some(false)` for unsigned integers
/// - `None` for floats
const NUMERIC_TYPE_MAP: &[(&str, u8, Option<bool>)] = &[
    ("u8", 8, Some(false)),
    ("u16", 16, Some(false)),
    ("u32", 32, Some(false)),
    ("u64", 64, Some(false)),
    ("u128", 128, Some(false)),
    ("i8", 8, Some(true)),
    ("i16", 16, Some(true)),
    ("i32", 32, Some(true)),
    ("i64", 64, Some(true)),
    ("i128", 128, Some(true)),
    ("f32", 32, None),
    ("f64", 64, None),
];

/// Converts a numeric type entry to a `ValueTypeModel`.
const fn numeric_entry_to_model(bits: u8, signed: Option<bool>) -> ValueTypeModel {
    match signed {
        Some(is_signed) => ValueTypeModel::Integer {
            bits,
            signed: is_signed,
        },
        None => ValueTypeModel::Float { bits },
    }
}

/// Looks up a normalized numeric spelling in the single source of width data.
fn parse_numeric_override(raw: &str) -> Option<ValueTypeModel> {
    NUMERIC_TYPE_MAP
        .iter()
        .find(|(name, _, _)| *name == raw)
        .map(|(_, bits, signed)| numeric_entry_to_model(*bits, *signed))
}

/// Extracts the inner text from a wrapper written with parentheses, colon, or angle brackets.
fn parse_wrapped<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    if let Some(after_prefix) = value.strip_prefix(prefix) {
        let trimmed = after_prefix.trim_start();
        if let Some(inner) = trimmed.strip_prefix('(').and_then(|v| v.strip_suffix(')')) {
            return Some(inner.trim());
        }
        if let Some(inner) = trimmed.strip_prefix(':') {
            return Some(inner.trim());
        }
        if let Some(inner) = trimmed.strip_prefix('<').and_then(|v| v.strip_suffix('>')) {
            return Some(inner.trim());
        }
    }
    None
}

/// Splits comma-separated enum spellings, trimming and dropping empty entries.
fn split_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Infers documentation metadata from a Rust type when no explicit override exists.
///
/// `Option` does not change the documented value type; vectors and maps preserve
/// their nested value model, falling back to a named custom type for unknown
/// elements. Unsupported scalar syntax returns `None` to represent no inferred
/// type information.
pub(super) fn infer_value_type(ty: &Type) -> Option<ValueTypeModel> {
    let base_type = unwrap_reference(ty);

    if let Some(inner) = option_inner(base_type) {
        return infer_value_type(inner);
    }

    if let Some(inner) = vec_inner(base_type) {
        let list_item = infer_value_type(inner).unwrap_or_else(|| custom_type(inner));
        return Some(ValueTypeModel::List {
            of: Box::new(list_item),
        });
    }

    if let Some((_, value_type)) = btree_map_inner(base_type).or_else(|| hash_map_inner(base_type))
    {
        let map_value = infer_value_type(value_type).unwrap_or_else(|| custom_type(value_type));
        return Some(ValueTypeModel::Map {
            of: Box::new(map_value),
        });
    }

    infer_scalar_type(base_type)
}

/// Reports whether a CLI field accepts multiple values through `Vec<T>`.
///
/// An optional vector is still multi-valued, while maps and nested wrappers do
/// not receive that CLI flag here.
pub(super) fn is_multi_value(ty: &Type) -> bool {
    let inner = option_inner(ty).unwrap_or(ty);
    vec_inner(inner).is_some()
}

/// Classifies a scalar path using built-in categories before custom fallback.
fn infer_scalar_type(ty: &Type) -> Option<ValueTypeModel> {
    let Type::Path(type_path) = ty else {
        return None;
    };
    let ident = type_path.path.segments.last()?.ident.to_string();

    // Check numeric types first using the shared mapping
    if let Some(model) = parse_numeric_override(&ident) {
        return Some(model);
    }

    match ident.as_str() {
        "String" | "str" => Some(ValueTypeModel::String),
        "bool" => Some(ValueTypeModel::Bool),
        "usize" | "isize" => Some(ValueTypeModel::Custom { name: ident }),
        "Duration" => Some(ValueTypeModel::Duration),
        "Path" | "PathBuf" => Some(ValueTypeModel::Path),
        "IpAddr" | "Ipv4Addr" | "Ipv6Addr" => Some(ValueTypeModel::IpAddr),
        "Hostname" => Some(ValueTypeModel::Hostname),
        "Url" => Some(ValueTypeModel::Url),
        _ => Some(custom_type(ty)),
    }
}

/// Preserves an unknown element type's final identifier for documentation.
fn custom_type(ty: &Type) -> ValueTypeModel {
    let name = type_ident_name(ty).unwrap_or_else(|| String::from("value"));
    ValueTypeModel::Custom { name }
}

/// Extracts the final path identifier, recursively looking through references.
fn type_ident_name(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(type_path) => type_path
            .path
            .segments
            .last()
            .map(|seg| seg.ident.to_string()),
        Type::Reference(reference) => type_ident_name(&reference.elem),
        _ => None,
    }
}

/// Removes one reference layer before recognizing the value's Rust type.
fn unwrap_reference(ty: &Type) -> &Type {
    if let Type::Reference(reference) = ty {
        reference.elem.as_ref()
    } else {
        ty
    }
}

#[cfg(test)]
mod tests {
    //! Collection support here is independent of clap default inference.

    use super::parser_leaf;
    use rstest::rstest;
    use syn::{Type, parse_quote};

    /// Traverse supported wrappers and reject leaves that cannot supply choices.
    #[rstest]
    #[case::nested_list(parse_quote!(Vec<Vec<Format>>), Some(parse_quote!(Format)))]
    #[case::nested_option(parse_quote!(Option<Option<Format>>), Some(parse_quote!(Format)))]
    #[case::boolean(parse_quote!(Vec<bool>), None)]
    #[case::map(parse_quote!(Option<BTreeMap<String, Format>>), None)]
    #[case::other(parse_quote!(Custom<Format>), None)]
    #[case::tuple(parse_quote!((Format, Format)), None)]
    fn parser_selection(#[case] field: Type, #[case] expected: Option<Type>) {
        assert_eq!(
            parser_leaf(&field),
            expected.as_ref(),
            "only supported wrappers should yield a non-boolean scalar for {field:?}"
        );
    }
}
