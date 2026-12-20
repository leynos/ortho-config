//! Type introspection helpers.
//!
//! These utilities perform shallow inspection of `syn::Type` values to
//! recognise wrapper types such as `Option<T>` and collection containers such
//! as `Vec<T>` and `BTreeMap<K, V>`.

use syn::{GenericArgument, PathArguments, Type};

/// The outer shape supported when clap's string default is inferred.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClapDefaultValueShape {
    /// A single value with no option or collection wrapper.
    Scalar,
    /// A value wrapped once in `Option<T>`.
    Option,
    /// A value wrapped once in `Vec<T>`.
    Vec,
}

/// The leaf type and outer shape needed to reproduce a clap string default.
#[derive(Clone)]
pub(crate) struct ClapDefaultValueType {
    /// Wrapper category retained after the supported outer layer is removed.
    pub shape: ClapDefaultValueShape,
    /// Type clap parses from the inferred default string.
    pub leaf: Type,
}

/// Check the namespace independently of the wrapper's type arguments.
/// For example, `std::vec` and `alloc::vec` can both qualify `Vec`.
fn standard_namespace(path: &syn::Path, module: &str, alternate: &str) -> bool {
    let mut segments = path.segments.iter().rev().skip(1);
    match (segments.next(), segments.next(), segments.next()) {
        (None, None, None) => path.leading_colon.is_none(),
        (Some(parent), Some(root), None) => {
            parent.arguments.is_none()
                && root.arguments.is_none()
                && parent.ident == module
                && (root.ident == "std" || root.ident == alternate)
        }
        _ => false,
    }
}

/// Recognize a bare or canonical standard wrapper without resolving aliases.
///
/// For example, `::core::option::Option<u8>` yields `u8`. A custom
/// `crate::option::Option<u8>` owns its behaviour even with the same suffix.
fn type_inner<'a>(ty: &'a Type, wrapper: &str, module: &str, alternate: &str) -> Option<&'a Type> {
    let Type::Path(p) = ty else {
        return None;
    };
    if p.qself.is_some() {
        return None;
    }
    let mut segments = p.path.segments.iter().rev();
    let last = segments.next()?;
    if last.ident != wrapper {
        return None;
    }
    if !standard_namespace(&p.path, module, alternate) {
        return None;
    }
    let PathArguments::AngleBracketed(args) = &last.arguments else {
        return None;
    };
    match args.args.first()? {
        GenericArgument::Type(inner) if args.args.len() == 1 => Some(inner),
        _ => None,
    }
}

/// Returns the inner type if `ty` is `Option<T>`.
///
/// This uses [`type_inner`], which is **not recursive**. It only inspects the
/// outermost layer, so `Option<Vec<T>>` yields `Vec<T>` rather than `T`.
pub(crate) fn option_inner(ty: &Type) -> Option<&Type> {
    type_inner(ty, "Option", "option", "core")
}

/// Returns the inner type if `ty` is `Box<T>`.
pub(crate) fn box_inner(ty: &Type) -> Option<&Type> {
    type_inner(ty, "Box", "boxed", "alloc")
}

/// Reaches the type that owns a nested requirement schema.
///
/// One outer `Option` is removed because its presence only makes the node
/// optional; `Box` (and `Option<Box<…>>`) wrappers are transparent to
/// composition. No other wrapper is unwrapped, so a collection marked nested
/// keeps its own type and fails the generated trait bound rather than silently
/// describing the wrong shape.
pub(crate) fn nested_schema_type(ty: &Type) -> &Type {
    let mut current = option_inner(ty).unwrap_or(ty);
    while let Some(inner) = box_inner(current) {
        current = inner;
    }
    current
}

/// Extracts the element type `T` if `ty` is `Vec<T>`.
///
/// Used internally by the derive macro to identify vector fields that
/// require special append merge logic.
pub(crate) fn vec_inner(ty: &Type) -> Option<&Type> {
    type_inner(ty, "Vec", "vec", "alloc")
}

/// Classifies a field type for parser-faithful clap `default_value` inference.
///
/// Only scalars, `Option<T>`, and `Vec<T>` are supported. Nested wrappers are
/// deliberately rejected because a single string default cannot faithfully
/// reconstruct their clap value shape without mirroring more clap internals.
pub(crate) fn clap_default_value_type(ty: &Type) -> Result<ClapDefaultValueType, &'static str> {
    let mut leaf = ty;
    let mut shape = None;

    loop {
        let next = option_inner(leaf)
            .map(|inner| (ClapDefaultValueShape::Option, inner))
            .or_else(|| vec_inner(leaf).map(|inner| (ClapDefaultValueShape::Vec, inner)));
        let Some((wrapper, inner)) = next else {
            break;
        };
        if shape.replace(wrapper).is_some() {
            return Err("nested `Option` and `Vec` wrappers");
        }
        leaf = inner;
    }

    if btree_map_inner(leaf).is_some() || hash_map_inner(leaf).is_some() {
        return Err("map fields");
    }
    if matches!(leaf, Type::Infer(_)) {
        return Err("an unresolved leaf type");
    }

    Ok(ClapDefaultValueType {
        shape: shape.unwrap_or(ClapDefaultValueShape::Scalar),
        leaf: leaf.clone(),
    })
}

/// Extracts the key and value types if `ty` is `BTreeMap<K, V>`.
///
/// The helper matches both plain and fully qualified
/// paths where the final segment is `BTreeMap`.
pub(crate) fn btree_map_inner(ty: &Type) -> Option<(&Type, &Type)> {
    map_inner(ty, "BTreeMap")
}

/// Extracts the key and value types if `ty` is `HashMap<K, V>`.
///
/// The helper mirrors [`btree_map_inner`], matching both plain and
/// fully-qualified paths where the final segment is `HashMap`.
pub(crate) fn hash_map_inner(ty: &Type) -> Option<(&Type, &Type)> {
    map_inner(ty, "HashMap")
}

/// Shared helper to extract key/value types from map-like containers.
fn map_inner<'a>(ty: &'a Type, wrapper: &str) -> Option<(&'a Type, &'a Type)> {
    let Type::Path(p) = ty else {
        return None;
    };
    let mut segs = p.path.segments.iter().rev();
    let last = segs.next()?;
    if last.ident != wrapper {
        return None;
    }
    let _ = segs.next();
    let PathArguments::AngleBracketed(args) = &last.arguments else {
        return None;
    };
    let mut type_args = args.args.iter().filter_map(|arg| match arg {
        GenericArgument::Type(inner) => Some(inner),
        _ => None,
    });
    Some((type_args.next()?, type_args.next()?))
}
