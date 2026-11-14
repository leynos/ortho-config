//! Integration coverage for localised clap parsing helpers.

use clap::{Args, CommandFactory, Parser, Subcommand};
use ortho_config::LanguageIdentifier;
use ortho_config::{
    ArgLocalizationIds, LocalizationArgs, LocalizeCmd, LocalizedParse, Localizer, NoOpLocalizer,
    OrthoConfig, OrthoConfigLocalization, OrthoConfigSubcommandDocs, langid, localize_clap_error,
    message_id_for, parse_localized_command,
};
use rstest::{fixture, rstest};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use tracing::Level;
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::Context;
use tracing_subscriber::prelude::*;
use tracing_subscriber::{Layer, Registry};

#[derive(Debug, Parser)]
#[command(name = "fixture", bin_name = "fixture")]
struct Fixture {
    #[arg(long, value_name = "PATH")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: FixtureCommand,
}

#[derive(Debug, PartialEq, Eq, clap::Subcommand)]
enum FixtureCommand {
    Greet(GreetArgs),
}

#[derive(Debug, PartialEq, Eq, clap::Args)]
struct GreetArgs {
    #[arg(long, value_name = "NAME")]
    name: Option<String>,
}

#[derive(Debug, Parser)]
#[command(name = "123-fixture", bin_name = "123-fixture")]
struct UnsafeFixture {
    #[arg(long, id = "bad.id")]
    bad: Option<String>,
}

#[derive(Default)]
struct RecordingLocalizer {
    ids: Mutex<Vec<String>>,
}

impl RecordingLocalizer {
    fn ids(&self) -> MutexGuard<'_, Vec<String>> {
        match self.ids.lock() {
            Ok(ids) => ids,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn recorded_ids(&self) -> BTreeSet<String> {
        self.ids().iter().cloned().collect()
    }
}

impl Localizer for RecordingLocalizer {
    fn lookup(&self, id: &str, _args: Option<&LocalizationArgs<'_>>) -> Option<String> {
        self.ids().push(id.to_owned());
        None
    }
}

struct MissingSubcommandLocalizer;

impl Localizer for MissingSubcommandLocalizer {
    fn lookup(&self, id: &str, args: Option<&LocalizationArgs<'_>>) -> Option<String> {
        if id != "clap-error-missing-subcommand" {
            return None;
        }

        let valid_subcommands = args
            .and_then(|localization_args| localization_args.get("valid_subcommands"))
            .map_or_else(|| "<missing>".to_owned(), |value| format!("{value:?}"));

        Some(format!("choose one of: {valid_subcommands}"))
    }
}

struct TranslatedLocalizer {
    locale: LanguageIdentifier,
    messages: BTreeMap<&'static str, &'static str>,
    hits: Mutex<Vec<String>>,
}

impl TranslatedLocalizer {
    fn new(
        locale: LanguageIdentifier,
        messages: impl IntoIterator<Item = (&'static str, &'static str)>,
    ) -> Self {
        Self {
            locale,
            messages: messages.into_iter().collect(),
            hits: Mutex::new(Vec::new()),
        }
    }

    fn hits(&self) -> MutexGuard<'_, Vec<String>> {
        match self.hits.lock() {
            Ok(hits) => hits,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn recorded_hits(&self) -> BTreeSet<String> {
        self.hits().iter().cloned().collect()
    }
}

impl Localizer for TranslatedLocalizer {
    fn lookup(&self, id: &str, _args: Option<&LocalizationArgs<'_>>) -> Option<String> {
        self.hits().push(id.to_owned());
        self.messages.get(id).map(ToString::to_string)
    }

    fn locale(&self) -> Option<&LanguageIdentifier> {
        Some(&self.locale)
    }
}

#[derive(Debug, Default)]
struct CapturedEvent {
    level: Option<Level>,
    fields: BTreeMap<String, String>,
}

#[derive(Default)]
struct CapturedEvents {
    events: Mutex<Vec<CapturedEvent>>,
}

impl CapturedEvents {
    fn events(&self) -> MutexGuard<'_, Vec<CapturedEvent>> {
        match self.events.lock() {
            Ok(events) => events,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

struct CaptureLayer(Arc<CapturedEvents>);

impl<S> Layer<S> for CaptureLayer
where
    S: tracing::Subscriber,
{
    fn on_event(&self, event: &tracing::Event<'_>, _context: Context<'_, S>) {
        let mut captured = CapturedEvent {
            level: Some(*event.metadata().level()),
            ..CapturedEvent::default()
        };
        event.record(&mut FieldVisitor {
            fields: &mut captured.fields,
        });
        self.0.events().push(captured);
    }
}

struct FieldVisitor<'fields> {
    fields: &'fields mut BTreeMap<String, String>,
}

impl Visit for FieldVisitor<'_> {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.fields
            .insert(field.name().to_owned(), value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.fields
            .insert(field.name().to_owned(), format!("{value:?}"));
    }
}

fn capture_events_during<R>(events: Arc<CapturedEvents>, f: impl FnOnce() -> R) -> R {
    let subscriber = Registry::default().with(CaptureLayer(events));
    tracing::subscriber::with_default(subscriber, f)
}

#[fixture]
fn missing_subcommand_localizer() -> MissingSubcommandLocalizer {
    MissingSubcommandLocalizer
}

#[fixture]
fn fallback_localizer() -> TranslatedLocalizer {
    TranslatedLocalizer::new(langid!("fr-FR"), [])
}

#[fixture]
fn translated_localizer() -> TranslatedLocalizer {
    TranslatedLocalizer::new(
        langid!("en-US"),
        [
            ("custom-fixture-about", "Translated fixture help"),
            ("custom-fixture-args-config-value_name", "SETTINGS"),
            ("custom-fixture-greet-about", "Translated greet help"),
            ("custom-fixture-greet-args-name-value_name", "RECIPIENT"),
        ],
    )
}

#[test]
fn try_parse_localized_from_parses_subcommand() {
    let parsed = Fixture::try_parse_localized_from(["fixture", "greet"], &NoOpLocalizer::new())
        .expect("fixture args should parse");

    assert_eq!(
        parsed.command,
        FixtureCommand::Greet(GreetArgs { name: None })
    );
}

#[test]
fn try_parse_localized_with_matches_returns_matches() {
    let (_parsed, matches) =
        Fixture::try_parse_localized_with_matches(["fixture", "greet"], &NoOpLocalizer::new())
            .expect("fixture args should parse");

    assert_eq!(matches.subcommand_name(), Some("greet"));
}

#[rstest]
fn parse_localized_command_uses_translated_metadata_on_success(
    translated_localizer: TranslatedLocalizer,
) {
    let command = Fixture::command()
        .with_base("custom.fixture")
        .localize(&translated_localizer);
    let (parsed, matches) = parse_localized_command::<Fixture, _, _>(
        command,
        [
            "fixture",
            "--config",
            "settings.toml",
            "greet",
            "--name",
            "Ada",
        ],
        &translated_localizer,
    )
    .expect("translated fixture args should parse");

    assert_eq!(parsed.config, Some(PathBuf::from("settings.toml")));
    assert_eq!(
        parsed.command,
        FixtureCommand::Greet(GreetArgs {
            name: Some("Ada".to_owned())
        })
    );
    assert_eq!(
        matches
            .get_one::<PathBuf>("config")
            .map(std::path::PathBuf::as_path),
        Some(PathBuf::from("settings.toml").as_path())
    );
    assert_eq!(
        translated_localizer.recorded_hits(),
        [
            "custom-fixture-about",
            "custom-fixture-after_help",
            "custom-fixture-after_long_help",
            "custom-fixture-args-config-help",
            "custom-fixture-args-config-long_help",
            "custom-fixture-args-config-value_name",
            "custom-fixture-greet-about",
            "custom-fixture-greet-after_help",
            "custom-fixture-greet-after_long_help",
            "custom-fixture-greet-args-name-help",
            "custom-fixture-greet-args-name-long_help",
            "custom-fixture-greet-args-name-value_name",
            "custom-fixture-greet-long_about",
            "custom-fixture-greet-long_version",
            "custom-fixture-greet-usage",
            "custom-fixture-greet-version",
            "custom-fixture-long_about",
            "custom-fixture-long_version",
            "custom-fixture-usage",
            "custom-fixture-version",
        ]
        .into_iter()
        .map(ToOwned::to_owned)
        .collect()
    );
}

#[test]
fn noop_localizer_matches_stock_clap() {
    let localized = capture_events_during(Arc::new(CapturedEvents::default()), || {
        Fixture::try_parse_localized_from(["fixture"], &NoOpLocalizer::new())
            .expect_err("missing subcommand should fail")
    });
    let stock = Fixture::command()
        .try_get_matches_from(["fixture"])
        .expect_err("stock clap should reject missing subcommand");

    assert_eq!(localized.to_string(), stock.to_string());
}

#[rstest]
fn from_arg_matches_error_retains_valid_subcommands(
    missing_subcommand_localizer: MissingSubcommandLocalizer,
) {
    let mut command = Fixture::command();
    command = command.subcommand_required(false);
    let err = parse_localized_command::<Fixture, _, _>(
        command.localize(&NoOpLocalizer::new()),
        ["fixture"],
        &missing_subcommand_localizer,
    )
    .expect_err("from_arg_matches should reject the missing subcommand");

    assert!(
        err.to_string().contains("greet"),
        "localized error should list valid subcommands: {err}"
    );
}

#[rstest]
fn missing_clap_error_translation_emits_warning_fields(fallback_localizer: TranslatedLocalizer) {
    let events = Arc::new(CapturedEvents::default());

    // `Io` is a translated kind with no fr-FR message in this localizer, so it
    // exercises the catalogue-gap path without being a display-only kind that
    // the matrix now passes straight through.
    let err = capture_events_during(Arc::clone(&events), || {
        localize_clap_error(
            clap::Error::raw(clap::error::ErrorKind::Io, "stock body"),
            &fallback_localizer,
        )
    });

    assert_eq!(
        err.kind(),
        clap::error::ErrorKind::Io,
        "the catalogue gap must not change the reported error kind"
    );
    assert_eq!(
        err.to_string(),
        "error: stock body",
        "the catalogue gap must retain clap's stock diagnostic"
    );
    let captured_events = events.events();
    let warning = captured_events
        .iter()
        .find(|event| event.level == Some(Level::WARN))
        .expect("missing translation warning should be emitted");
    assert_eq!(
        warning.fields.get("identifier").map(String::as_str),
        Some("clap-error-io"),
        "the warning should name the missing translation identifier"
    );
    assert_eq!(
        warning.fields.get("error_kind").map(String::as_str),
        Some("Io"),
        "the warning should name the clap error kind"
    );
    assert_eq!(
        warning.fields.get("locale").map(String::as_str),
        Some("fr-FR"),
        "the warning should name the locale that lacked the message"
    );
}

// Agreement coverage lives in a shared module below `support/` so Cargo does
// not also discover it as a standalone integration test, and this file stays
// within the repository's 400-line limit.
#[path = "support/localized_parse_agreement.rs"]
mod agreement;

// Hidden-subcommand coverage follows the same arrangement.
#[path = "support/localized_parse_hidden.rs"]
mod hidden;
