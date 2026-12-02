//! Trybuild fixture locking the public locale-resolver paths.
//!
//! This file must compile. It imports every shipped resolver through both
//! documented paths and cross-assigns values between them, so a type that
//! stops being re-exported, or a path that stops naming the same type, fails
//! to compile here. It also holds each resolver as `Arc<dyn LocaleResolver>`,
//! which fails if the trait loses object safety.

use ortho_config::localizer::{
    ConfigLocaleResolver as ConfigViaModule, EnvLocaleResolver as EnvViaModule,
    FixedLocaleResolver as FixedViaModule, LocaleResolver as ResolverViaModule,
};
use ortho_config::{
    ConfigLocaleResolver, EnvLocaleResolver, FixedLocaleResolver, LanguageIdentifier,
    LocaleResolver, langid,
};
use std::sync::Arc;

/// An external implementor: the trait must be implementable outside the crate.
struct ExternalResolver;

impl LocaleResolver for ExternalResolver {
    fn boot_locale(&self) -> LanguageIdentifier {
        langid!("en-GB")
    }
}

/// Holds a value built through one path where the other path is expected.
fn requires_root_type(value: FixedLocaleResolver) -> FixedLocaleResolver {
    value
}

/// Holds a value built through the module path where the root is expected.
fn requires_module_type(value: FixedViaModule) -> FixedViaModule {
    value
}

fn main() {
    // Both paths name one type, in both directions.
    let _ = requires_root_type(FixedViaModule::new(langid!("en-GB")));
    let _ = requires_module_type(FixedLocaleResolver::new(langid!("en-GB")));

    // The configured resolver accepts a trait object from either path.
    let primary: Arc<dyn LocaleResolver> = Arc::new(FixedLocaleResolver::new(langid!("en-GB")));
    let configured: ConfigLocaleResolver = ConfigViaModule::new(primary, Some(langid!("ja")));
    let _: ConfigViaModule = configured.clone();
    // It is also usable through the trait object every resolver shares.
    let configured_shared: Arc<dyn LocaleResolver> = Arc::new(configured);
    let _ = configured_shared.boot_locale();

    // A module-path trait object is the same trait the root exposes.
    let primary: Arc<dyn ResolverViaModule> = Arc::new(FixedViaModule::new(langid!("en-GB")));
    let _ = ConfigLocaleResolver::new(primary, None);

    // The environment resolver is one type at both paths, and object-safe.
    let environment: EnvLocaleResolver = EnvViaModule::from_process_env();
    let environment: Arc<dyn ResolverViaModule> = Arc::new(environment);
    let _ = environment.boot_locale();

    // An application-defined resolver keeps the provided merge rules.
    let external: Arc<dyn LocaleResolver> = Arc::new(ExternalResolver);
    let _ = external.merged_locale(Some("fr-CA"));
    let _ = ConfigLocaleResolver::new(external, None);
}
