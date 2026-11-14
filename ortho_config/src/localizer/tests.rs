//! Unit tests for localisation helpers and Fluent-backed behaviour.

use super::*;
use crate::langid;
use rstest::rstest;
use std::sync::{Arc, Mutex};

mod support_localizers {
    //! Localizer doubles shared by the localization tests.

    use crate as crate_root;
    include!("../../tests/support/localizers.rs");
}
use support_localizers::ArgumentEchoLocalizer;

#[rstest]
fn localizes_clap_errors_when_translation_exists() {
    use clap::{Arg, Command, error::ContextKind};

    let mut command = Command::new("demo").arg(Arg::new("path").required(true).value_name("PATH"));
    let error = command
        .try_get_matches_from_mut(["demo"])
        .expect_err("missing required argument should raise a clap error");
    let original = error.to_string();
    let expected_argument = match error.get(ContextKind::InvalidArg) {
        Some(clap::error::ContextValue::Strings(values)) => values.join(", "),
        Some(clap::error::ContextValue::String(value)) => value.clone(),
        _ => String::from("<none>"),
    };

    let localised = localize_clap_error(error, &ArgumentEchoLocalizer::new("<none>"));
    let rendered = localised.to_string();

    assert!(
        rendered.contains("clap-error-missing-argument"),
        "expected clap error id in localised output: {rendered}"
    );
    assert!(
        rendered.contains(&expected_argument),
        "expected argument context '{expected_argument}' in output: {rendered}"
    );
    assert_ne!(
        rendered, original,
        "localised output should differ from the default clap message"
    );
}

#[rstest]
fn falls_back_to_stock_clap_message_when_translation_missing() {
    use clap::{Arg, Command};

    let mut command = Command::new("demo").arg(Arg::new("path").required(true));
    let error = command
        .try_get_matches_from_mut(["demo"])
        .expect_err("missing required argument should raise a clap error");
    let original = error.to_string();

    let localised = localize_clap_error(error, &NoOpLocalizer::new());

    assert_eq!(
        localised.to_string(),
        original,
        "expected to fall back to the stock clap message when localisation fails"
    );
}

#[rstest]
fn localizes_clap_errors_with_command_enriches_valid_subcommands() {
    use clap::Command;

    struct CapturingLocalizer {
        captured: Arc<Mutex<Option<String>>>,
    }

    impl Localizer for CapturingLocalizer {
        fn lookup(&self, _id: &str, args: Option<&LocalizationArgs<'_>>) -> Option<String> {
            // let-chains are edition-2024 only, stabilised in Rust 1.88 (2025-06-26).
            if let Some(args_map) = args
                && let Some(FluentValue::String(text)) = args_map.get("valid_subcommands")
            {
                let mut guard = self.captured.lock().expect("capture mutex poisoned");
                *guard = Some(text.to_string());
            }
            None
        }
    }

    let mut command = Command::new("demo")
        .subcommand(Command::new("greet"))
        .subcommand(Command::new("take-leave"))
        .subcommand_required(true);

    let error = command
        .try_get_matches_from_mut(["demo"])
        .expect_err("missing subcommand should produce a clap error");

    let captured = Arc::new(Mutex::new(None));
    let localizer = CapturingLocalizer {
        captured: Arc::clone(&captured),
    };

    let rendered = localize_clap_error_with_command(error, &localizer, Some(&command));
    assert!(
        !rendered.to_string().is_empty(),
        "localized error should render to a non-empty string"
    );

    let valid_subcommands = captured
        .lock()
        .expect("capture mutex poisoned")
        .clone()
        .expect("expected valid_subcommands localization arg to be provided");

    assert!(
        valid_subcommands.contains("greet") && valid_subcommands.contains("take-leave"),
        "expected valid_subcommands arg to contain all subcommands, got: {valid_subcommands}"
    );
}

#[rstest]
fn passes_through_display_help_errors() {
    use clap::error::ErrorKind;

    let help_error = clap::Error::raw(ErrorKind::DisplayHelp, "help text");
    let localised = localize_clap_error(help_error, &NoOpLocalizer::new());

    assert_eq!(
        localised.kind(),
        ErrorKind::DisplayHelp,
        "DisplayHelp errors should be passed through unchanged"
    );
}

/// Asserts clap-owned surfaces are returned untouched without any lookup.
///
/// Help and version text is rendered by clap itself and is not catalogue
/// content, so the pipeline must neither replace nor even consult it. The
/// localizer returns conspicuous text to prove a lookup would have changed the
/// output.
#[rstest]
#[case::display_help(clap::error::ErrorKind::DisplayHelp)]
#[case::display_help_on_missing_argument_or_subcommand(
    clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
)]
#[case::display_version(clap::error::ErrorKind::DisplayVersion)]
fn display_only_kinds_skip_the_localizer(#[case] kind: clap::error::ErrorKind) {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct ConspicuousLocalizer {
        lookups: Arc<AtomicUsize>,
    }

    impl Localizer for ConspicuousLocalizer {
        fn lookup(&self, _id: &str, _args: Option<&LocalizationArgs<'_>>) -> Option<String> {
            self.lookups.fetch_add(1, Ordering::SeqCst);
            Some(String::from("CONSPICUOUS REPLACEMENT"))
        }
    }

    let lookups = Arc::new(AtomicUsize::new(0));
    let localizer = ConspicuousLocalizer {
        lookups: Arc::clone(&lookups),
    };
    let error = clap::Error::raw(kind, "stock surface\nUsage: demo [OPTIONS]");
    let stock = error.to_string();

    let localised = localize_clap_error(error, &localizer);

    assert_eq!(localised.kind(), kind, "{kind:?} should keep its kind");
    assert_eq!(
        localised.to_string(),
        stock,
        "{kind:?} should keep clap's own surface"
    );
    assert_eq!(
        lookups.load(Ordering::SeqCst),
        0,
        "{kind:?} must not consult the catalogue"
    );
}

/// Asserts a missing subcommand translates from clap's own context.
///
/// The real parse supplies `valid_subcommands`, so the catalogue message can
/// name the available choices; clap's rendered usage tail must survive.
#[rstest]
fn missing_subcommand_translates_from_clap_context() {
    use clap::{Command, error::ErrorKind};

    struct NamedLocalizer;

    impl Localizer for NamedLocalizer {
        fn lookup(&self, id: &str, args: Option<&LocalizationArgs<'_>>) -> Option<String> {
            if id != "clap-error-missing-subcommand" {
                return None;
            }
            let subcommands = match args.and_then(|values| values.get("valid_subcommands")) {
                Some(FluentValue::String(text)) => text.to_string(),
                _ => String::new(),
            };
            Some(format!("Choose a subcommand from: {subcommands}"))
        }
    }

    let mut command = Command::new("demo")
        .subcommand(Command::new("greet"))
        .subcommand(Command::new("take-leave"))
        .subcommand_required(true);
    let error = command
        .try_get_matches_from_mut(["demo"])
        .expect_err("missing subcommand should produce a clap error");
    assert_eq!(error.kind(), ErrorKind::MissingSubcommand);

    let rendered = localize_clap_error(error, &NamedLocalizer).to_string();

    assert!(
        rendered.contains("Choose a subcommand from:"),
        "expected the translated body, got: {rendered}"
    );
    assert!(
        rendered.contains("greet") && rendered.contains("take-leave"),
        "expected every available subcommand, got: {rendered}"
    );
    assert!(
        rendered.contains("Usage: demo <COMMAND>"),
        "expected the rendered usage tail to survive, got: {rendered}"
    );
    assert!(
        !rendered.contains('{'),
        "no placeholder should remain unresolved: {rendered}"
    );
}

#[rstest]
fn translated_error_preserves_tail() {
    use std::sync::atomic::{AtomicBool, Ordering};

    struct TailCheckingLocalizer {
        called: AtomicBool,
    }

    impl Localizer for TailCheckingLocalizer {
        fn lookup(&self, id: &str, _args: Option<&LocalizationArgs<'_>>) -> Option<String> {
            self.called.store(true, Ordering::SeqCst);
            Some(format!("{id}:translated"))
        }
    }

    let error = clap::Error::raw(
        clap::error::ErrorKind::UnknownArgument,
        "error: original\nUsage: demo [OPTIONS]",
    );
    let localizer = TailCheckingLocalizer {
        called: AtomicBool::new(false),
    };

    let localised = localize_clap_error(error, &localizer);
    let rendered = localised.to_string();

    assert!(
        localizer.called.load(Ordering::SeqCst),
        "localizer should have been invoked"
    );
    assert!(
        rendered.contains("clap-error-unknown-argument:translated"),
        "expected translated prefix, got {rendered}"
    );
    assert!(
        rendered.contains("Usage: demo [OPTIONS]"),
        "expected usage tail to be preserved, got {rendered}"
    );
}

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

#[rstest]
fn clap_error_formatter_is_cloneable_and_invokes_localizer() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    struct CountingLocalizer {
        hits: Arc<AtomicUsize>,
    }

    impl Localizer for CountingLocalizer {
        fn lookup(&self, _id: &str, _args: Option<&LocalizationArgs<'_>>) -> Option<String> {
            self.hits.fetch_add(1, Ordering::SeqCst);
            None
        }
    }

    let hits = Arc::new(AtomicUsize::new(0));
    let localizer = Arc::new(CountingLocalizer {
        hits: Arc::clone(&hits),
    });
    let formatter = clap_error_formatter(localizer);
    let cloned = formatter.clone();

    let err = clap::Error::raw(clap::error::ErrorKind::UnknownArgument, "boom");
    let _ = formatter(err);
    let err2 = clap::Error::raw(clap::error::ErrorKind::UnknownArgument, "boom");
    let _ = cloned(err2);

    assert_eq!(
        hits.load(Ordering::SeqCst),
        2,
        "formatter closure should delegate to localize_clap_error for each call"
    );
}
