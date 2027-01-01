//! Compile-fail fixture: the live boot handle must not be cloneable.
//!
//! The handle owns a uniquely armed missed-completion guard, so cloning it
//! would either double-report or silently drop one obligation.

use ortho_config::{
    BootLocalizer, FixedLocaleResolver, LanguageIdentifier, LocaleResolver, LocalizerSelection,
    NoOpLocalizer, langid,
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
    let duplicate = handle.clone();
    drop(duplicate);
    handle.complete_terminal(ortho_config::TerminalReason::Help);
}
