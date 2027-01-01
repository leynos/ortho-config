//! Compile-fail fixture: finalization consumes the live boot handle.
//!
//! The returned snapshot has no transition methods, so a second
//! finalization or terminal completion must not compile.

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
    let _final_snapshot = handle.finalize(None);
    let _again = handle.finalize(Some("fr-CA"));
    handle.complete_terminal(TerminalReason::Help);
}
