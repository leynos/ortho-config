//! Regression coverage for `valid_subcommands` source precedence.
//!
//! The command-tree fallback for the localized missing-subcommand diagnostic
//! must not name subcommands that `clap` hides, because stock help omits them.
//! These tests pin each branch of the precedence rule: nonempty `clap` context
//! wins verbatim, otherwise visible direct children supply the list, and an
//! empty visible set omits the key so the caller falls back to `clap`'s own
//! message.

use super::*;
use crate::FluentValue;
use clap::{
    Command,
    error::{ContextKind, ContextValue, Error as ClapError, ErrorKind},
};
use rstest::rstest;
use std::sync::{Arc, Mutex, PoisonError};

/// Renders a captured argument value as the interpolated text a catalogue sees.
///
/// `FluentValue` has no `Display` implementation, so the string variant is
/// unwrapped directly; any other variant would mean the formatter produced an
/// argument shape these tests do not expect.
fn interpolated_text(value: &FluentValue<'_>) -> Option<String> {
    match value {
        FluentValue::String(text) => Some(text.to_string()),
        _ => None,
    }
}

/// One localization lookup exactly as the formatter presented it.
#[derive(Clone, Debug)]
struct CapturedCall {
    /// Identifier the formatter resolved the error kind to.
    id: String,
    /// `valid_subcommands` text, absent when the lookup carried no such key.
    argument: Option<String>,
}

/// Records the last lookup made by the formatter.
#[derive(Default)]
struct CapturingLocalizer {
    last: Arc<Mutex<Option<CapturedCall>>>,
}

impl CapturingLocalizer {
    fn new() -> Self {
        Self::default()
    }

    /// Returns the last recorded lookup, or `None` if unconsulted.
    fn captured(&self) -> Option<CapturedCall> {
        self.last
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Localizer for CapturingLocalizer {
    fn lookup(&self, id: &str, args: Option<&LocalizationArgs<'_>>) -> Option<String> {
        let argument = args
            .and_then(|values| values.get("valid_subcommands"))
            .and_then(interpolated_text);
        let mut guard = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        *guard = Some(CapturedCall {
            id: id.to_owned(),
            argument,
        });
        // Returning `None` keeps the original error, so the assertions below
        // observe the arguments rather than translated output.
        None
    }
}

/// Builds `demo` with one visible and one hidden subcommand.
fn mixed_command() -> Command {
    Command::new("demo")
        .disable_help_subcommand(true)
        .subcommand(Command::new("greet"))
        .subcommand(Command::new("internal").hide(true))
}

/// Builds a `demo` command tree with the supplied children and no help subcommand.
fn command_with(children: impl IntoIterator<Item = Command>) -> Command {
    children.into_iter().fold(
        Command::new("demo").disable_help_subcommand(true),
        Command::subcommand,
    )
}

/// Builds a bare missing-subcommand error with no `clap` context.
fn missing_subcommand_error() -> ClapError {
    ClapError::raw(ErrorKind::MissingSubcommand, "a subcommand is required")
}

/// Inserts raw `clap` context values into a missing-subcommand error.
fn with_valid_subcommand_context(mut error: ClapError, values: Vec<String>) -> ClapError {
    error.insert(ContextKind::ValidSubcommand, ContextValue::Strings(values));
    error
}

fn localize(error: ClapError, command: Option<&Command>) -> (CapturingLocalizer, String) {
    let localizer = CapturingLocalizer::new();
    let rendered = localize_clap_error_with_command(error, &localizer, command).to_string();
    (localizer, rendered)
}

#[rstest]
#[case::absent_context(None)]
#[case::empty_context(Some(Vec::new()))]
fn fallback_lists_only_visible_subcommands(#[case] context: Option<Vec<String>>) {
    let mut error = missing_subcommand_error();
    if let Some(values) = context {
        error = with_valid_subcommand_context(error, values);
    }
    let command = mixed_command();

    let (localizer, rendered) = localize(error, Some(&command));
    let call = localizer
        .captured()
        .expect("the localizer should be consulted for a missing subcommand");

    assert_eq!(
        call.id, "clap-error-missing-subcommand",
        "the missing-subcommand kind must map onto its catalogue id"
    );
    assert_eq!(
        call.argument.as_deref(),
        Some("greet"),
        "the fallback should name only the visible child; rendered: {rendered}"
    );
}

#[rstest]
fn nonempty_clap_context_is_forwarded_verbatim() {
    let error =
        with_valid_subcommand_context(missing_subcommand_error(), vec!["context-only".to_owned()]);
    let command = mixed_command();

    let (localizer, rendered) = localize(error, Some(&command));
    let call = localizer
        .captured()
        .expect("the localizer should be consulted for a missing subcommand");

    assert_eq!(
        call.id, "clap-error-missing-subcommand",
        "unexpected message id"
    );
    assert_eq!(
        call.argument.as_deref(),
        Some("context-only"),
        "clap-supplied context must outrank the command tree; rendered: {rendered}"
    );
}

#[rstest]
fn all_hidden_and_empty_trees_omit_valid_subcommands() {
    let all_hidden = command_with([Command::new("internal").hide(true)]);

    for (label, command) in [
        ("all hidden", all_hidden),
        ("no children", command_with([])),
    ] {
        let (localizer, rendered) = localize(missing_subcommand_error(), Some(&command));
        let call = localizer
            .captured()
            .expect("the localizer should be consulted for a missing subcommand");

        assert_eq!(
            call.id, "clap-error-missing-subcommand",
            "{label}: message id"
        );
        assert_eq!(
            call.argument, None,
            "{label}: no usable subcommand source should omit the key; rendered: {rendered}"
        );
    }
}

#[rstest]
fn absent_command_leaves_clap_context_as_the_only_source() {
    let error = with_valid_subcommand_context(
        missing_subcommand_error(),
        vec!["greet".to_owned(), "take-leave".to_owned()],
    );

    let (localizer, _rendered) = localize(error, None);
    let call = localizer
        .captured()
        .expect("the localizer should be consulted for a missing subcommand");

    assert_eq!(
        call.argument.as_deref(),
        Some("greet, take-leave"),
        "context values should be joined with a comma and space"
    );
}
