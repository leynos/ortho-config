//! Property tests for POSIX locale interpretation.
//!
//! The exhaustive enumeration in `posix_tests` is complete over a small token
//! alphabet. These properties sample beyond it: one spells valid tags with
//! random separators, case, and suffixes, and one feeds arbitrary text to
//! establish totality and the clean-output promise. The module is separate so
//! each test module stays within the repository's line limit.

use super::posix::interpret_posix_locale;
use super::tests::is_tag_text;
use proptest::prelude::*;

/// Strategy for a two- or three-letter language subtag.
fn language_strategy() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::char::range('a', 'z'), 2..=3)
        .prop_map(|letters| letters.into_iter().collect())
}

/// Strategy for a four-letter script subtag, generated in lowercase.
fn script_strategy() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::char::range('a', 'z'), 4..=4)
        .prop_map(|letters| letters.into_iter().collect())
}

/// Strategy for a region subtag, two letters or three digits.
fn region_strategy() -> impl Strategy<Value = String> {
    prop_oneof![
        prop::collection::vec(prop::char::range('a', 'z'), 2..=2)
            .prop_map(|letters| letters.into_iter().collect::<String>().to_ascii_uppercase()),
        prop::collection::vec(prop::char::range('0', '9'), 3..=3)
            .prop_map(|digits| digits.into_iter().collect()),
    ]
}

/// Strategy for a five- to eight-character variant subtag.
fn variant_strategy() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::char::range('a', 'z'), 5..=8)
        .prop_map(|letters| letters.into_iter().collect())
}

/// Capitalise the first letter of a lowercase script subtag.
fn titlecase(script: &str) -> String {
    let mut letters = script.chars();
    let Some(first) = letters.next() else {
        return String::new();
    };
    format!("{}{}", first.to_ascii_uppercase(), letters.as_str())
}

/// One generated tag and the way a case spells it.
#[derive(Debug, Clone)]
struct TagCase {
    /// Language subtag, lowercase.
    language: String,
    /// Optional script subtag, lowercase.
    script: Option<String>,
    /// Optional region subtag, in display case.
    region: Option<String>,
    /// Variant subtags, lowercase.
    variants: Vec<String>,
    /// Whether every ASCII letter is upper-cased.
    uppercase: bool,
    /// Whether `-` separators become `_`.
    use_underscore: bool,
    /// Codeset or modifier text appended after the tag.
    suffix: &'static str,
    /// Whether surrounding whitespace is added.
    pad: bool,
}

impl TagCase {
    /// Build the tag as the parser will display it.
    ///
    /// Variants are sorted and deduplicated because the parser does both.
    fn canonical(&self) -> String {
        let mut tag = self.language.clone();
        if let Some(script) = &self.script {
            tag.push('-');
            tag.push_str(&titlecase(script));
        }
        if let Some(region) = &self.region {
            tag.push('-');
            tag.push_str(region);
        }
        let mut variants = self.variants.clone();
        variants.sort();
        variants.dedup();
        for variant in &variants {
            tag.push('-');
            tag.push_str(variant);
        }
        tag
    }

    /// Spell the tag the way this case requests.
    fn spelled(&self) -> String {
        let canonical = self.canonical();
        let cased = if self.uppercase {
            canonical.to_ascii_uppercase()
        } else {
            canonical
        };
        let separated = if self.use_underscore {
            cased.replace('-', "_")
        } else {
            cased
        };
        let suffixed = format!("{separated}{}", self.suffix);
        if self.pad {
            format!("  {suffixed}  ")
        } else {
            suffixed
        }
    }
}

/// Strategy for a tag and the way one case spells it.
fn tag_case_strategy() -> impl Strategy<Value = TagCase> {
    (
        language_strategy(),
        prop::option::of(script_strategy()),
        prop::option::of(region_strategy()),
        prop::collection::vec(variant_strategy(), 0..=2),
        any::<bool>(),
        any::<bool>(),
        prop::sample::select(vec!["", ".UTF-8", "@euro", ".UTF-8@euro"]),
        any::<bool>(),
    )
        .prop_map(
            |(language, script, region, variants, uppercase, use_underscore, suffix, pad)| {
                TagCase {
                    language,
                    script,
                    region,
                    variants,
                    uppercase,
                    use_underscore,
                    suffix,
                    pad,
                }
            },
        )
}

proptest! {
    /// A valid tag spelled with other separators, case, or suffixes keeps its
    /// meaning. The expected value is built from the generated subtags, so the
    /// oracle never parses text.
    #[test]
    fn spelling_variants_name_the_same_locale(case in tag_case_strategy()) {
        let expected = case.canonical();
        prop_assert_eq!(
            interpret_posix_locale(&case.spelled()).map(|locale| locale.to_string()),
            Some(expected.clone()),
            "the spelled tag should name {}",
            expected
        );
    }

    /// Arbitrary text never panics, and any accepted value is a clean tag.
    #[test]
    fn arbitrary_text_is_total_and_clean(text in any::<String>()) {
        if let Some(locale) = interpret_posix_locale(&text) {
            let rendered = locale.to_string();
            prop_assert!(
                is_tag_text(&rendered, false),
                "interpreted {:?} produced non-tag output {:?}",
                text,
                rendered
            );
        }
    }
}
