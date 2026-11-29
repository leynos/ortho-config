//! Coverage for hidden subcommands in localized missing-subcommand errors.
//!
//! `clap`'s parser raises `MissingSubcommand` with its own `ValidSubcommand`
//! context, while the `FromArgMatches` conversion raises a raw error with no
//! context and relies on the command-tree fallback. These tests pin that the
//! fallback lists only visible children and that the parser path forwards
//! `clap`'s context verbatim.

use super::MissingSubcommandLocalizer;
use clap::{
    Command, CommandFactory, FromArgMatches, Parser, Subcommand,
    error::{ContextKind, ContextValue},
};
use ortho_config::{
    FluentValue, LocalizationArgs, LocalizeCmd, Localizer, NoOpLocalizer, parse_localized_command,
};
use std::sync::{Mutex, PoisonError};

#[derive(Debug, Parser)]
#[command(name = "hidden-fixture", bin_name = "hidden-fixture")]
struct HiddenFixture {
    #[command(subcommand)]
    command: HiddenCommand,
}

#[derive(Debug, Subcommand)]
enum HiddenCommand {
    Greet,
    #[command(hide = true)]
    Internal,
}

/// Records the `valid_subcommands` text offered to the catalogue.
#[derive(Default)]
struct CapturingSubcommands {
    captured: Mutex<Option<String>>,
}

impl CapturingSubcommands {
    fn captured(&self) -> Option<String> {
        self.captured
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Localizer for CapturingSubcommands {
    fn lookup(&self, id: &str, args: Option<&LocalizationArgs<'_>>) -> Option<String> {
        if id != "clap-error-missing-subcommand" {
            return None;
        }
        let text = args
            .and_then(|values| values.get("valid_subcommands"))
            .and_then(|value| match value {
                FluentValue::String(text) => Some(text.to_string()),
                _ => None,
            });
        let mut guard = self.captured.lock().unwrap_or_else(PoisonError::into_inner);
        *guard = text;
        // Declining the translation keeps the original error available while
        // the captured argument records what the catalogue would have seen.
        None
    }
}

/// Builds a command that reaches conversion instead of stock help.
///
/// The derive enables `arg_required_else_help`, which turns an empty command
/// line into a help request, so both flags are relaxed to reach the
/// `FromArgMatches` conversion error this module exercises.
fn relaxed_command() -> Command {
    HiddenFixture::command()
        .subcommand_required(false)
        .arg_required_else_help(false)
}

#[test]
fn noop_localizer_preserves_the_stock_conversion_error() {
    let mut stock_command = relaxed_command();
    let stock_matches = stock_command
        .try_get_matches_from_mut(["hidden-fixture"])
        .expect("the relaxed command should accept no subcommand");
    let stock_error = HiddenFixture::from_arg_matches(&stock_matches)
        .expect_err("the required subcommand should fail conversion");

    let localized = parse_localized_command::<HiddenFixture, _, _>(
        relaxed_command().localize(&NoOpLocalizer::new()),
        ["hidden-fixture"],
        &NoOpLocalizer::new(),
    )
    .expect_err("the required subcommand should fail conversion");

    assert_eq!(
        localized.kind(),
        stock_error.kind(),
        "localized and stock conversion errors should agree on the kind"
    );
    assert_eq!(
        localized.to_string(),
        stock_error.to_string(),
        "NoOpLocalizer should preserve the stock conversion text"
    );
}

#[test]
fn conversion_error_offers_only_visible_subcommands() {
    let localized = parse_localized_command::<HiddenFixture, _, _>(
        relaxed_command().localize(&NoOpLocalizer::new()),
        ["hidden-fixture"],
        &MissingSubcommandLocalizer,
    )
    .expect_err("the required subcommand should fail conversion");

    let rendered = localized.to_string();
    assert!(
        rendered.contains("greet"),
        "the visible subcommand should be offered: {rendered}"
    );
    assert!(
        !rendered.contains("internal"),
        "the hidden subcommand must not be offered: {rendered}"
    );
}

#[test]
fn parser_path_forwards_clap_valid_subcommand_context() {
    let mut stock_command = HiddenFixture::command().arg_required_else_help(false);
    let stock_error = stock_command
        .try_get_matches_from_mut(["hidden-fixture"])
        .expect_err("a missing required subcommand should fail parsing");
    let stock_context = match stock_error.get(ContextKind::ValidSubcommand) {
        Some(ContextValue::Strings(values)) => values.join(", "),
        other => panic!("stock clap should supply ValidSubcommand context, got {other:?}"),
    };

    let recorder = CapturingSubcommands::default();
    let localized = parse_localized_command::<HiddenFixture, _, _>(
        HiddenFixture::command()
            .arg_required_else_help(false)
            .localize(&NoOpLocalizer::new()),
        ["hidden-fixture"],
        &recorder,
    )
    .expect_err("a missing required subcommand should fail parsing");

    assert_eq!(
        localized.kind(),
        clap::error::ErrorKind::MissingSubcommand,
        "the parser path should reject a missing subcommand"
    );
    assert!(
        stock_context.contains("internal"),
        "clap should supply every subcommand name on the parser path, \
         including hidden ones; context: {stock_context}"
    );
    assert_eq!(
        recorder.captured().as_deref(),
        Some(stock_context.as_str()),
        "the localized message should forward clap's own context verbatim"
    );
}
