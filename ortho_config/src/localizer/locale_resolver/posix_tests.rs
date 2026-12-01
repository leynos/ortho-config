//! Tests for POSIX locale interpretation.
//!
//! The text rules are checked three ways. A bounded exhaustive enumeration
//! covers every sequence of up to five tokens from the alphabet that exposed
//! the review's faults, against the real parser. A property test spells valid
//! tags with random separators, case, and suffixes, so the rules are not only
//! checked on the enumerated shapes. A second property feeds arbitrary text to
//! establish totality and the clean-output promise.

use super::posix::{interpret_posix_locale, is_portable};
use crate::{LanguageIdentifier, langid};
use proptest::prelude::*;
use rstest::rstest;

/// Tokens whose short sequences expose the interpreter's edge cases.
const TOKENS: [&str; 8] = ["C", "POSIX", "aa", "1", "_", ".", "@", " "];

/// Deepest token sequence the exhaustive enumeration reaches.
const MAX_TOKENS: usize = 5;

/// The portable locale every portable name means.
fn portable_locale() -> LanguageIdentifier {
    langid!("en-US")
}

/// The implementation the interpreter replaced, frozen as an oracle.
///
/// It mirrors the `hello_world` example's parser at the time of replacement:
/// trim, map the whole value `C` or `POSIX` to English, strip at the first
/// `.`, replace underscores, and parse.
fn example_parse(value: &str) -> Option<LanguageIdentifier> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == "C" || trimmed == "POSIX" {
        return Some(portable_locale());
    }
    let without_encoding = trimmed.split('.').next()?;
    let normalized = without_encoding.replace('_', "-");
    normalized.parse().ok()
}

/// Every string of zero to five tokens from [`TOKENS`], in token order.
fn enumerated_strings() -> Vec<String> {
    let mut strings = vec![String::new()];
    let mut frontier = vec![String::new()];
    for _ in 0..MAX_TOKENS {
        let mut next = Vec::new();
        for prefix in &frontier {
            for token in TOKENS {
                let mut candidate = prefix.clone();
                candidate.push_str(token);
                strings.push(candidate.clone());
                next.push(candidate);
            }
        }
        frontier = next;
    }
    strings
}

/// Return the language-and-territory text of a value, as the interpreter sees it.
fn base_of(value: &str) -> &str {
    value.trim().split(['.', '@']).next().map_or("", str::trim)
}

/// Report whether every byte of the text may appear in a language tag.
fn is_tag_alphabet(text: &str) -> bool {
    text.bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// Report whether the rendered tag contains only tag characters.
fn is_clean(rendered: &str) -> bool {
    rendered
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

/// Check INV-base, INV-portable, INV-extension, and INV-clean exhaustively.
///
/// The enumeration is complete over the token alphabet, not over all strings;
/// the property tests below sample beyond it. Non-vacuity counters assert that
/// the oracle and the interpreter both accepted inputs, that the interpreter
/// newly accepted some, and that portable names occurred, so no assertion can
/// hold by never running.
#[test]
fn the_text_rules_hold_over_every_short_token_sequence() {
    let strings = enumerated_strings();
    assert_eq!(
        strings.len(),
        37_449,
        "the enumeration must cover every sequence of up to five tokens"
    );

    let mut example_accepted = 0;
    let mut newly_accepted = 0;
    let mut portable = 0;

    for value in &strings {
        let interpreted = interpret_posix_locale(value);
        let base = base_of(value);

        check_clean_and_base(value, base, interpreted.as_ref());

        // INV-portable: the portable names are usable and mean English, so
        // they shadow any later variable.
        if matches!(base, "C" | "POSIX") {
            portable += 1;
            assert_eq!(
                interpreted,
                Some(portable_locale()),
                "the portable name in {value:?} must mean en-US"
            );
            assert!(
                is_portable(value),
                "the portable name in {value:?} must be classified as portable"
            );
        }

        match check_extension(value, base, interpreted.as_ref()) {
            Extension::Accepted => example_accepted += 1,
            Extension::Rejected if interpreted.is_some() => newly_accepted += 1,
            Extension::Rejected => {}
        }
    }

    // The planning run over the same alphabet found these counts. Pinning
    // them catches a rule change that quietly widens or narrows the domain.
    assert_eq!(example_accepted, 2_740, "the oracle's acceptance changed");
    assert_eq!(
        newly_accepted, 4_236,
        "the set of newly accepted values changed"
    );
    assert_eq!(portable, 3_078, "the set of portable values changed");
}

/// Whether the frozen parser accepted an enumerated value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Extension {
    /// The frozen parser rejected the value, so only the new rules decide.
    Rejected,
    /// The frozen parser accepted the value, so its meaning must be kept.
    Accepted,
}

/// Check INV-clean and the four INV-base spellings for one enumerated value.
///
/// The suffix, surrounding whitespace, and the separator spelling must never
/// decide the answer, and no accepted value may render outside the tag
/// alphabet.
fn check_clean_and_base(value: &str, base: &str, interpreted: Option<&LanguageIdentifier>) {
    if let Some(locale) = interpreted {
        let rendered = locale.to_string();
        assert!(
            is_clean(&rendered),
            "value {value:?} produced non-tag output {rendered:?}"
        );
    }
    assert_eq!(
        interpret_posix_locale(base).as_ref(),
        interpreted,
        "the codeset or modifier of {value:?} changed the result"
    );
    assert_eq!(
        interpret_posix_locale(value.trim()).as_ref(),
        interpreted,
        "surrounding whitespace in {value:?} changed the result"
    );
    assert_eq!(
        interpret_posix_locale(&value.replace('_', "-")).as_ref(),
        interpreted,
        "exchanging underscores for hyphens in {value:?} changed the result"
    );
    assert_eq!(
        interpret_posix_locale(&value.replace('-', "_")).as_ref(),
        interpreted,
        "exchanging hyphens for underscores in {value:?} changed the result"
    );
}

/// Apply INV-extension, returning whether the frozen parser accepted `value`.
///
/// A value the old parser accepted without punctuation must keep its meaning;
/// a POSIX base is the one deliberate correction.
fn check_extension(value: &str, base: &str, interpreted: Option<&LanguageIdentifier>) -> Extension {
    let Some(oracle) = example_parse(value) else {
        return Extension::Rejected;
    };
    let old_text = value.trim().split('.').next().unwrap_or_default();
    if base == "POSIX" {
        assert_eq!(
            interpreted,
            Some(&portable_locale()),
            "a POSIX base in {value:?} must now mean en-US"
        );
    } else if is_tag_alphabet(old_text) {
        assert_eq!(
            interpreted,
            Some(&oracle),
            "the interpreter changed the meaning of {value:?}"
        );
    }
    Extension::Accepted
}

/// Named values cover every row of the decided table and the parser's quirks.
#[rstest]
#[case::portable_c("C", Some(langid!("en-US")))]
#[case::portable_c_codeset("C.UTF-8", Some(langid!("en-US")))]
#[case::portable_c_modifier("C@x", Some(langid!("en-US")))]
#[case::portable_posix("POSIX", Some(langid!("en-US")))]
#[case::portable_posix_codeset("POSIX.UTF-8", Some(langid!("en-US")))]
#[case::portable_posix_modifier("POSIX@x", Some(langid!("en-US")))]
#[case::bare_language("en", Some(langid!("en")))]
#[case::territory("ja_JP", Some(langid!("ja-JP")))]
#[case::codeset("ja_JP.UTF-8", Some(langid!("ja-JP")))]
#[case::modifier("de_DE@euro", Some(langid!("de-DE")))]
#[case::space_before_codeset("ja_JP .UTF-8", Some(langid!("ja-JP")))]
#[case::padded("  ja_JP  ", Some(langid!("ja-JP")))]
#[case::empty("", None)]
#[case::blank("   ", None)]
#[case::malformed_region("en_1@ab", None)]
#[case::parser_variant("en-1.ab", None)]
#[case::parser_sign("en-@abc", None)]
#[case::parser_space_variant("POSIX_1 aa", None)]
#[case::parser_punctuation_variant("en-1!ab", None)]
#[case::escape_sequence("en-\u{1b}[31m", None)]
#[case::real_word("english", Some(langid!("english")))]
#[case::undetermined("und", Some(langid!("und")))]
#[case::unset_word("unset", Some(langid!("unset")))]
fn named_values_are_interpreted(#[case] value: &str, #[case] expected: Option<LanguageIdentifier>) {
    assert_eq!(
        interpret_posix_locale(value),
        expected,
        "unexpected interpretation of {value:?}"
    );
}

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

/// Build the tag as the parser will display it.
///
/// Variants are sorted and deduplicated because the parser does both.
fn canonical_tag(
    language: &str,
    script: Option<&str>,
    region: Option<&str>,
    variants: &[String],
) -> String {
    let mut tag = language.to_owned();
    if let Some(script_text) = script {
        tag.push('-');
        tag.push_str(&titlecase(script_text));
    }
    if let Some(region_text) = region {
        tag.push('-');
        tag.push_str(region_text);
    }
    let mut sorted_variants = variants.to_vec();
    sorted_variants.sort();
    sorted_variants.dedup();
    for variant in &sorted_variants {
        tag.push('-');
        tag.push_str(variant);
    }
    tag
}

/// How a canonical tag is re-spelled for one property case.
#[derive(Debug, Clone, Copy)]
struct Spelling<'suffix> {
    /// Whether every ASCII letter is upper-cased.
    uppercase: bool,
    /// Whether `-` separators become `_`.
    use_underscore: bool,
    /// Codeset or modifier text appended after the tag.
    suffix: &'suffix str,
    /// Whether surrounding whitespace is added.
    pad: bool,
}

/// Spell a canonical tag with the requested case, separator, suffix, and padding.
fn spell(canonical: &str, spelling: Spelling<'_>) -> String {
    let cased = if spelling.uppercase {
        canonical.to_ascii_uppercase()
    } else {
        canonical.to_owned()
    };
    let separated = if spelling.use_underscore {
        cased.replace('-', "_")
    } else {
        cased
    };
    let suffixed = format!("{separated}{}", spelling.suffix);
    if spelling.pad {
        format!("  {suffixed}  ")
    } else {
        suffixed
    }
}

proptest! {
    /// A valid tag spelled with other separators, case, or suffixes keeps its
    /// meaning. The expected value is built from the generated subtags, so the
    /// oracle never parses text.
    #[test]
    fn spelling_variants_name_the_same_locale(
        language in language_strategy(),
        script in prop::option::of(script_strategy()),
        region in prop::option::of(region_strategy()),
        variants in prop::collection::vec(variant_strategy(), 0..=2),
        uppercase in any::<bool>(),
        use_underscore in any::<bool>(),
        suffix in prop::sample::select(vec!["", ".UTF-8", "@euro", ".UTF-8@euro"]),
        pad in any::<bool>(),
    ) {
        let expected = canonical_tag(&language, script.as_deref(), region.as_deref(), &variants);
        let spelled = spell(
            &expected,
            Spelling {
                uppercase,
                use_underscore,
                suffix,
                pad,
            },
        );

        prop_assert_eq!(
            interpret_posix_locale(&spelled).map(|locale| locale.to_string()),
            Some(expected.clone()),
            "spelling {:?} should name {}",
            spelled,
            expected
        );
    }

    /// Arbitrary text never panics, and any accepted value is a clean tag.
    #[test]
    fn arbitrary_text_is_total_and_clean(text in any::<String>()) {
        if let Some(locale) = interpret_posix_locale(&text) {
            let rendered = locale.to_string();
            prop_assert!(
                is_clean(&rendered),
                "interpreted {:?} produced non-tag output {:?}",
                text,
                rendered
            );
        }
    }
}
