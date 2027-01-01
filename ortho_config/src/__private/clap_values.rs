//! Convert a clap parser's advertised values into documentation metadata.

use clap::builder::ValueParser;

/// Collects visible canonical names in parser order, without aliases.
///
/// ```
/// use ortho_config::__private::{clap, visible_canonical_values};
/// use clap::builder::ValueParser;
///
/// let formats = ValueParser::from(["json", "yaml"]);
/// assert_eq!(visible_canonical_values(&formats), ["json", "yaml"], "preserve order");
/// assert!(visible_canonical_values(&ValueParser::string()).is_empty(), "free text");
/// ```
#[must_use]
pub fn visible_canonical_values(parser: &ValueParser) -> Vec<String> {
    parser
        .possible_values()
        .into_iter()
        .flatten()
        .filter(|value| !value.is_hide_set())
        .map(|value| value.get_name().to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    //! Exercise clap's public parser metadata, including omitted variants.

    use super::{ValueParser, visible_canonical_values};
    use clap::{ValueEnum, builder::PossibleValue};
    use rstest::rstest;

    /// Visible, hidden and skipped variants in declaration order.
    #[derive(Clone, ValueEnum)]
    enum Format {
        /// The alias must never replace or supplement the canonical name.
        #[value(alias = "json")]
        TextFile,
        /// Accepted by the parser but hidden from help.
        #[value(hide = true)]
        Hidden,
        /// Omitted by clap before metadata collection.
        #[value(skip)]
        Skipped,
        /// A case-sensitive spelling supplied by the author.
        #[value(name = "CSV")]
        CommaSeparated,
    }

    /// An enum with a non-default naming convention.
    #[derive(Clone, ValueEnum)]
    #[value(rename_all = "snake_case")]
    enum Mode {
        /// A compound name that exposes the separator.
        DryRun,
    }

    /// A custom implementation with no possible value for its sole variant.
    #[derive(Clone)]
    struct Omitted;

    impl ValueEnum for Omitted {
        fn value_variants<'a>() -> &'a [Self] {
            &[Self]
        }

        fn to_possible_value(&self) -> Option<PossibleValue> {
            None
        }
    }

    /// An enumeration without variants.
    #[derive(Clone, ValueEnum)]
    enum Empty {}

    /// Verify the skipped variant disappears before canonical name collection.
    #[test]
    fn skipped_variant_is_not_a_parser_choice() {
        assert!(
            Format::Skipped.to_possible_value().is_none(),
            "clap must omit the skipped variant before conversion"
        );
    }

    /// Preserve parser order and exact spelling while excluding hidden records.
    #[rstest]
    #[case::canonical(clap::value_parser!(Format).into(), &["text-file", "CSV"])]
    #[case::renamed(clap::value_parser!(Mode).into(), &["dry_run"])]
    #[case::omitted(clap::value_parser!(Omitted).into(), &[])]
    #[case::empty(clap::value_parser!(Empty).into(), &[])]
    #[case::unrestricted(ValueParser::string(), &[])]
    fn only_visible_names_survive(#[case] parser: ValueParser, #[case] expected: &[&str]) {
        assert_eq!(
            visible_canonical_values(&parser),
            expected,
            "only canonical names should survive in parser order"
        );
    }
}
