//! Hidden-subcommand behaviour for localized clap diagnostics.
//!
//! `clap` never lists a hidden subcommand in stock help, so a localized
//! fallback must not introduce one either. These tests cover the filtered
//! fallback catalogue and the all-hidden case that returns the original error.

use super::*;
use crate::langid;
use rstest::rstest;
use std::sync::{Arc, Mutex};

/// Removes Fluent's invisible direction-isolation marks around placeables.
fn strip_isolates(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

/// Returns the first rendered line without Fluent isolates or clap's `error:`
/// decoration.
///
/// The translated text is placed back into a raw `clap` error, whose `Display`
/// implementation re-adds the `error: ` prefix, so the decoration is removed
/// here to assert the catalogue output itself.
fn message_line(rendered: &str) -> String {
    let first = rendered.lines().next().unwrap_or_default();
    strip_isolates(first.strip_prefix("error: ").unwrap_or(first))
}

/// Builds a missing-subcommand fixture with one visible and one hidden child.
fn mixed_command() -> clap::Command {
    clap::Command::new("demo")
        .disable_help_subcommand(true)
        .subcommand(clap::Command::new("greet"))
        .subcommand(clap::Command::new("internal").hide(true))
}

/// Builds a context-free missing-subcommand error with a rendered usage tail.
fn missing_subcommand_with_usage() -> clap::Error {
    clap::Error::raw(
        clap::error::ErrorKind::MissingSubcommand,
        "a subcommand is required\n\nUsage: demo <COMMAND>",
    )
}

#[rstest]
#[case::en_us(langid!("en-US"), "Missing subcommand. Available options: greet")]
#[case::ja(langid!("ja"), "サブコマンドが必要です。利用可能なオプション: greet")]
fn embedded_catalogues_omit_hidden_subcommands(
    #[case] locale: crate::LanguageIdentifier,
    #[case] expected_first_line: &str,
) {
    let localizer =
        FluentLocalizer::embedded(locale).expect("embedded catalogue should build for the locale");
    let rendered = localize_clap_error_with_command(
        missing_subcommand_with_usage(),
        &localizer,
        Some(&mixed_command()),
    )
    .to_string();

    let first_line = message_line(&rendered);
    assert_eq!(
        first_line, expected_first_line,
        "the translated first line should list only the visible subcommand"
    );
    assert!(
        !first_line.contains("internal"),
        "hidden subcommand names must not reach the translated message"
    );
    assert!(
        rendered
            .lines()
            .any(|line| line.contains("Usage: demo <COMMAND>")),
        "the original usage tail should survive localization: {rendered}"
    );
}

#[rstest]
fn all_hidden_subcommands_keep_the_original_error() {
    let issues: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let reporter: FormattingIssueReporter = {
        let captured_issues = Arc::clone(&issues);
        Arc::new(move |issue: &FormattingIssue| {
            captured_issues
                .lock()
                .expect("formatting issue mutex poisoned")
                .push(issue.id.clone());
        })
    };
    let localizer = FluentLocalizer::builder(langid!("en-US"))
        .with_error_reporter(reporter)
        .try_build()
        .expect("embedded catalogue should build");

    let error = missing_subcommand_with_usage();
    let original_kind = error.kind();
    let original_rendering = error.to_string();
    let hidden_only = clap::Command::new("demo")
        .disable_help_subcommand(true)
        .subcommand(clap::Command::new("internal").hide(true));

    let localized = localize_clap_error_with_command(error, &localizer, Some(&hidden_only));

    assert_eq!(
        localized.kind(),
        original_kind,
        "an unusable catalogue message should return the original error kind"
    );
    assert_eq!(
        localized.to_string(),
        original_rendering,
        "an unusable catalogue message should return the original rendering"
    );
    assert_eq!(
        *issues.lock().expect("formatting issue mutex poisoned"),
        vec!["clap-error-missing-subcommand".to_owned()],
        "the missing valid_subcommands placeholder should be reported"
    );
}
