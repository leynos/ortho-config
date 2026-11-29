// Localizer doubles for hidden-subcommand diagnostics.
//
// This file is included by test modules that only need the
// `valid_subcommands` echo, keeping unrelated doubles out of their
// compilation unit (and their dead-code analysis).
use crate_root::{LocalizationArgs, Localizer};
use ortho_l10n::FluentValue;

/// Echoes `valid_subcommands` so a test can see which names a catalogue message
/// would interpolate.
///
/// Returns `None` when the argument is absent, which preserves the original
/// `clap` error instead of inventing an empty list.
#[derive(Debug, Clone, Copy)]
pub struct ValidSubcommandsEchoLocalizer;

impl Localizer for ValidSubcommandsEchoLocalizer {
    fn lookup(&self, id: &str, args: Option<&LocalizationArgs<'_>>) -> Option<String> {
        if id != "clap-error-missing-subcommand" {
            return None;
        }
        let listed = args
            .and_then(|values| values.get("valid_subcommands"))
            .and_then(|value| match value {
                FluentValue::String(text) => Some(text.to_string()),
                _ => None,
            })?;
        Some(format!("choose: {listed}"))
    }
}