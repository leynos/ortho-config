//! Compare the expanded public surface of the locked registry caller.
use quote::ToTokens;
use std::collections::BTreeSet;
use syn::{ImplItem, Item};

fn canonical(tokens: impl ToTokens) -> String {
    tokens
        .to_token_stream()
        .to_string()
        .replace(":: ortho_config", "ortho_config")
        .replace(":: std :: result :: Result", "Result")
        .replace(":: std :: vec :: Vec", "Vec")
        .replace(":: std :: option :: Option", "Option")
        .replace("std :: result :: Result", "Result")
        .replace(" , )", " )")
        .replace(" ,)", ")")
        .replace(" , >", " >")
        .replace(" ", "")
}

/// Compare signatures independently of parameter spelling and trailing commas.
fn method_api(mut method: syn::ImplItemFn) -> String {
    for arg in &mut method.sig.inputs {
        if let syn::FnArg::Typed(input) = arg {
            input.pat = Box::new(syn::parse_quote!(_));
        }
    }
    if method.sig.inputs.trailing_punct() {
        method.sig.inputs.pop_punct();
    }
    format!("{}{}", canonical(method.vis), canonical(method.sig))
}

/// Retain the public type of each associated item while excluding values.
fn member_api(member: ImplItem) -> String {
    match member {
        ImplItem::Fn(method) => method_api(method),
        ImplItem::Const(c) => format!("{}const{}:{}", canonical(c.vis), c.ident, canonical(c.ty)),
        other => canonical(other),
    }
}

fn surface(source: &str) -> syn::Result<BTreeSet<String>> {
    let mut inventory = BTreeSet::new();
    for item in syn::parse_file(source)?.items {
        let Item::Impl(block) = item else { continue };
        let owner = canonical(&block.self_ty);
        if !matches!(owner.as_str(), "ServeArgs" | "Network" | "Action") {
            continue;
        }
        let path = block
            .trait_
            .as_ref()
            .map(|(path, _)| canonical(path))
            .unwrap_or_default();
        if path.starts_with("clap::") || path.starts_with("::core::") {
            continue;
        }
        let head = format!(
            "{owner} {path} {} {}",
            canonical(&block.generics),
            canonical(&block.generics.where_clause)
        );
        inventory.insert(head.trim_end().to_owned());
        for member in block.items {
            let api = member_api(member);
            inventory.insert(
                format!("{head} {api}")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
    }
    Ok(inventory)
}

fn main() -> syn::Result<()> {
    let compiler = surface(include_str!("real.rs"))?;
    let editor = surface(include_str!("projection.rs"))?;
    for item in compiler.difference(&editor) {
        println!("missing {item}");
    }
    for item in editor.difference(&compiler) {
        println!("extra {item}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Negative controls for both directions of the projection check.
    use super::surface;

    #[test]
    fn detects_drift_in_the_real_expansion() -> syn::Result<()> {
        let original = include_str!("projection.rs");
        let actual = surface(original)?;
        let altered = surface(&original.replace("merge_from_layers", "fabricated_method"))?;
        assert!(
            actual
                .difference(&altered)
                .any(|item| item.contains("merge_from_layers")),
            "the missing public merge method must be visible"
        );
        assert!(
            altered
                .difference(&actual)
                .any(|item| item.contains("fabricated_method")),
            "the fabricated method must be visible"
        );
        Ok(())
    }
}
