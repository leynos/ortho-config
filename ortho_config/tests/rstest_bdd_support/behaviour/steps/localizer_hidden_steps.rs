//! Steps covering hidden subcommands in localized missing-subcommand errors.
//!
//! The scenario reaches the error through `clap`'s `FromArgMatches` conversion,
//! which raises a raw `MissingSubcommand` error without context. Localization
//! therefore depends on the command-tree fallback: the path that must exclude
//! hidden commands so the message matches what stock help shows.

use crate::rstest_bdd_support::scenario_state::LocalizerContext;
use anyhow::{Result, anyhow, ensure};
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use ortho_config::localize_clap_error_with_command;
use rstest_bdd_macros::{given, then, when};

mod hidden_localizers {
    //! Localizer doubles for hidden-subcommand diagnostics.

    use ortho_config as crate_root;
    include!("../../../support/hidden_localizers.rs");
}
use hidden_localizers::ValidSubcommandsEchoLocalizer;

/// Minimal parser used to reach the conversion error.
#[derive(Debug, Parser)]
#[command(name = "demo", bin_name = "demo")]
struct DemoCli {
    #[command(subcommand)]
    command: DemoCommand,
}

#[derive(Debug, Subcommand)]
enum DemoCommand {
    Greet,
    #[command(hide = true)]
    Internal,
}

#[given("a subcommand-echo localizer")]
fn subcommand_echo_localizer(context: &LocalizerContext) {
    context
        .localizer
        .set(Box::new(ValidSubcommandsEchoLocalizer));
}

#[when("I localize a conversion-path error for a hidden subcommand tree")]
fn localize_conversion_missing_subcommand_error(context: &LocalizerContext) -> Result<()> {
    let mut command = DemoCli::command()
        .subcommand_required(false)
        .arg_required_else_help(false);
    let matches = command
        .try_get_matches_from_mut(["demo"])
        .map_err(|error| {
            anyhow!("the relaxed demo command should accept no subcommand: {error}")
        })?;
    let error = DemoCli::from_arg_matches(&matches)
        .err()
        .ok_or_else(|| anyhow!("the required demo subcommand should fail conversion"))?
        .with_cmd(&command);

    let rendered = context
        .localizer
        .with_ref(|localizer| {
            localize_clap_error_with_command(error, localizer.as_ref(), Some(&command)).to_string()
        })
        .ok_or_else(|| anyhow!("localizer must be initialised before localisation"))?;
    context.resolved.set(rendered);
    Ok(())
}

/// Applies an assertion to the first line of the last resolved message.
///
/// `preserve` restores the message so a second assertion step can inspect it.
fn with_first_line<R, F>(context: &LocalizerContext, preserve: bool, f: F) -> Result<R>
where
    F: FnOnce(&str) -> Result<R>,
{
    let actual = context
        .resolved
        .take()
        .ok_or_else(|| anyhow!("expected a resolved message"))?;
    let result = f(actual.lines().next().unwrap_or_default())?;
    if preserve {
        context.resolved.set(actual);
    }
    Ok(result)
}

#[then("the first line of the localized text contains {expected}")]
fn first_line_contains(context: &LocalizerContext, expected: String) -> Result<()> {
    with_first_line(context, true, |line| {
        ensure!(
            line.contains(&expected),
            "expected {expected:?} in the first line {line:?}"
        );
        Ok(())
    })
}

#[then("the first line of the localized text omits {unexpected}")]
fn first_line_omits(context: &LocalizerContext, unexpected: String) -> Result<()> {
    with_first_line(context, false, |line| {
        ensure!(
            !line.contains(&unexpected),
            "did not expect {unexpected:?} in the first line {line:?}"
        );
        Ok(())
    })
}
