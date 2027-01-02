//! Compile-fail fixture: a final snapshot carries no completion obligation.
//!
//! Finalization returns a plain snapshot, so asking it to complete a
//! terminal outcome or finalize again must not compile.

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
    let final_snapshot = BootLocalizer::new(resolver, select).build().finalize(None);
    final_snapshot.complete_terminal(TerminalReason::Other);
    let _again = final_snapshot.finalize(None);
}
