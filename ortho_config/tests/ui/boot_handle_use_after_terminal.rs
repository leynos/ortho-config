//! Compile-fail fixture: a terminal completion ends the handle's lifetime.
//!
//! Terminal completion consumes the handle for a help, version, parse or
//! configuration exit, so finalizing it afterwards must not compile.

use ortho_config::{
    BootLocalizer, FixedLocaleResolver, LanguageIdentifier, LocaleResolver, LocalizerSelection,
    NoOpLocalizer, TerminalReason, langid,
};
use std::convert::Infallible;
use std::sync::Arc;

fn select(locale: &LanguageIdentifier) -> Result<LocalizerSelection, Infallible> {
    let localizer: Arc<dyn ortho_config::Localizer> = Arc::new(NoOpLocalizer::new());
    Ok(LocalizerSelection::new(localizer, locale.clone()))
}

fn main() {
    let resolver: Arc<dyn LocaleResolver> = Arc::new(FixedLocaleResolver::new(langid!("en-GB")));
    let handle = BootLocalizer::new(resolver, select).build();
    handle.complete_terminal(TerminalReason::Version);
    let _final_snapshot = handle.finalize(Some("fr-CA"));
}
