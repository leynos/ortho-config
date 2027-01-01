//! Configuration-owned Clap adapters, locale resolution, and compatibility
//! runtime re-exports.

pub use ortho_l10n::{
    FluentBundleSource, FluentLocalizer, FluentLocalizerBuilder, FluentLocalizerError, FluentValue,
    FormattingIssue, FormattingIssueReporter, LocalizationArgs, Localizer, NoOpLocalizer,
    message_id_for,
};

mod boot;
mod clap_command;
mod clap_error;
mod clap_error_ids;
mod locale_resolver;
mod localization_ids;

pub use boot::{
    BootHandle, BootLocalizer, LocalizerBuildFailure, LocalizerBuildPhase, LocalizerSelection,
    LocalizerSnapshot, TerminalReason,
};
pub use clap_command::{LocalizeCmd, LocalizedParse, WithBase, parse_localized_command};
pub use clap_error::{clap_error_formatter, localize_clap_error, localize_clap_error_with_command};
pub use clap_error_ids::{CLAP_ERROR_IDS, ClapErrorTranslation};
pub use locale_resolver::{
    ConfigLocaleResolver, EnvLocaleResolver, FixedLocaleResolver, LocaleResolver,
};
pub use localization_ids::{ArgLocalizationIds, OrthoConfigLocalization};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_hidden;
#[cfg(test)]
#[path = "visible_subcommands_tests.rs"]
mod visible_subcommands_tests;
