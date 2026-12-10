//! Property coverage for positional index accounting.
//!
//! A generated sequence mixes declared, unreadable, skipped, flattened,
//! subcommand, bare-bool, and undeclared fields. An independent model of
//! clap's implicit counter is compared with the resolver, so a regression in
//! declaration-order accounting fails rather than producing a plausible but
//! wrong index.

use proptest::prelude::*;
use quote::quote;

use super::{ClapTrailingVarArg, VarArg, advance_index, resolve_clap_args};

/// One generated field kind.
#[derive(Debug, Clone)]
enum Kind {
    /// A declared positional, with an optional explicit index.
    Positional { index: Option<u16> },
    /// A named option.
    Named,
    /// A skipped field.
    Skipped,
    /// A flattened container.
    Flattened,
    /// A subcommand selector.
    Selector,
    /// A bare boolean without a declaration.
    BareBool,
    /// A positional whose value name cannot be read.
    Unreadable,
    /// A spelling whose path may be a `None` reset.
    PathSpelling,
    /// A field with no clap declaration.
    Undeclared,
}

impl Kind {
    /// Whether this kind proves the struct is a clap command.
    const fn is_clap_marker(&self) -> bool {
        matches!(
            self,
            Self::Positional { .. }
                | Self::Named
                | Self::Skipped
                | Self::Flattened
                | Self::Selector
                | Self::Unreadable
                | Self::PathSpelling
        )
    }
}

fn kind() -> impl Strategy<Value = Kind> {
    prop_oneof![
        prop::option::of(1u16..=6).prop_map(|index| Kind::Positional { index }),
        Just(Kind::Named),
        Just(Kind::Skipped),
        Just(Kind::Flattened),
        Just(Kind::Selector),
        Just(Kind::BareBool),
        Just(Kind::Unreadable),
        Just(Kind::PathSpelling),
        Just(Kind::Undeclared),
    ]
}

/// Builds one struct's field tokens from the generated kinds.
fn tokens(kinds: &[Kind]) -> proc_macro2::TokenStream {
    let fields = kinds.iter().enumerate().map(|(position, kind)| {
        let name = quote::format_ident!("field_{position}");
        match kind {
            Kind::Positional { index: Some(index) } => quote! {
                #[arg(value_name = "VALUE", index = #index)]
                #name: String
            },
            Kind::Positional { index: None } => quote! {
                #[arg(value_name = "VALUE")]
                #name: String
            },
            Kind::Named => quote! {
                #[arg(long)]
                #name: Option<String>
            },
            Kind::Skipped => quote! {
                #[arg(skip)]
                #name: String
            },
            Kind::Flattened => quote! {
                #[command(flatten)]
                #name: Shared
            },
            Kind::Selector => quote! {
                #[command(subcommand)]
                #name: Commands
            },
            Kind::BareBool => quote! { #name: bool },
            Kind::Unreadable => quote! {
                #[arg(value_name = CONST_NAME)]
                #name: String
            },
            Kind::PathSpelling => quote! {
                #[arg(long = PATH_NAME)]
                #name: String
            },
            Kind::Undeclared => quote! { #name: String },
        }
    });
    quote! { #( #fields, )* }
}

proptest! {
    #[test]
    fn resolver_matches_the_implicit_index_model(
        kinds in prop::collection::vec(kind(), 0..8),
        container_trailing_var_arg in any::<bool>(),
    ) {
        let (fields, attrs) = super::test_support::declarations(&tokens(&kinds));
        let setting = ClapTrailingVarArg::from(container_trailing_var_arg);
        let resolved = resolve_clap_args(&fields, &attrs, false, &setting)
            .expect("generated declarations should resolve");

        let declares = kinds.iter().any(Kind::is_clap_marker);
        if !declares {
            prop_assert!(
                resolved.is_empty(),
                "a struct with no clap marker publishes no arguments"
            );
            return Ok(());
        }

        let mut counter = 1u16;
        let mut indices_unknown = false;
        let mut published = Vec::new();
        let mut hidden: Option<u16> = None;
        for (position, kind) in kinds.iter().enumerate() {
            let name = format!("field_{position}");
            match kind {
                Kind::Positional { index: Some(index) } => {
                    let argument = resolved
                        .get(&name)
                        .expect("an explicit positional should resolve");
                    let positional = argument
                        .positional
                        .as_ref()
                        .expect("an explicit positional should carry an index");
                    prop_assert!(!argument.is_unpublished);
                    prop_assert!(!positional.implicit);
                    prop_assert_eq!(positional.index, *index);
                    published.push(*index);
                }
                Kind::Positional { index: None } | Kind::Undeclared => {
                    if indices_unknown {
                        let unpublished = resolved
                            .get(&name)
                            .is_some_and(|argument| argument.is_unpublished);
                        prop_assert!(
                            unpublished,
                            "an implicit index after an unknown shape must be unpublished"
                        );
                    } else {
                        let argument = resolved
                            .get(&name)
                            .expect("an implicit operand should resolve");
                        let positional = argument
                            .positional
                            .as_ref()
                            .expect("an implicit operand should carry an index");
                        prop_assert!(!argument.is_unpublished);
                        prop_assert!(positional.implicit);
                        prop_assert_eq!(positional.index, counter);
                        published.push(counter);
                        counter += 1;
                    }
                }
                Kind::Unreadable => {
                    prop_assert!(
                        !resolved.contains_key(&name),
                        "an unreadable declaration publishes no CLI metadata"
                    );
                    if !indices_unknown {
                        hidden = Some(hidden.map_or(counter, |known| known.max(counter)));
                        counter += 1;
                    }
                }
                Kind::Flattened | Kind::PathSpelling => {
                    indices_unknown = true;
                    prop_assert!(!resolved.contains_key(&name));
                }
                Kind::Selector | Kind::BareBool => {
                    prop_assert!(!resolved.contains_key(&name));
                }
                Kind::Named | Kind::Skipped => {
                    let argument = resolved
                        .get(&name)
                        .expect("a declared named or skipped field should resolve");
                    prop_assert!(argument.positional.is_none());
                }
            }
        }

        // clap gives the container setting to the positional with the highest
        // index, which must be a published operand the resolver can name.
        let highest = published.iter().copied().max();
        let expects_greedy = container_trailing_var_arg
            && !indices_unknown
            && highest.is_some_and(|top| hidden.is_none_or(|index| index <= top));
        let marked: Vec<_> = resolved
            .iter()
            .filter(|(_, argument)| {
                matches!(
                    argument.positional.as_ref().map(|positional| &positional.var_arg),
                    Some(VarArg::Literal(true))
                )
            })
            .collect();
        if expects_greedy {
            prop_assert_eq!(
                marked.len(),
                1,
                "exactly the last published operand should be greedy"
            );
            let (_, argument) = marked
                .first()
                .copied()
                .expect("exactly one operand is greedy");
            let index = argument
                .positional
                .as_ref()
                .expect("a greedy operand is positional")
                .index;
            prop_assert_eq!(
                Some(index),
                highest,
                "the greedy operand should carry clap's highest index"
            );
        } else {
            prop_assert!(
                marked.is_empty(),
                "no operand should be marked greedy when the last is unknown"
            );
        }
    }

    #[test]
    fn advance_index_stops_at_the_u16_boundary(start in 1u16..=u16::MAX) {
        let field: syn::Field = syn::parse_quote! { value: String };
        let mut next = start;
        let result = advance_index(&field, &mut next);
        if start == u16::MAX {
            prop_assert!(result.is_err(), "the counter must report overflow");
        } else {
            prop_assert_eq!(
                result.expect("an index below the boundary advances"),
                start
            );
            prop_assert_eq!(next, start + 1);
        }
    }
}
