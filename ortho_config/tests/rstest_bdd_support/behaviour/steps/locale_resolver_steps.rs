//! Steps covering locale resolution before and after configuration merges.
//!
//! The scenario state lives with its steps rather than in the shared
//! `scenario_state` module, as `cargo_steps` does, so this fixture family stays
//! isolated and the shared module stays within the repository's size limit.
//! Placeholder values arrive as domain types rather than raw strings, so a
//! malformed locale fails in the step's own parsing with a named value.

use anyhow::{Result, anyhow, ensure};
use ortho_config::{
    ConfigLocaleResolver, EnvLocaleResolver, FixedLocaleResolver, LanguageIdentifier,
    LocaleResolver, MapEnv,
};
use rstest::fixture;
use rstest_bdd::Slot;
use rstest_bdd_macros::{ScenarioState, given, then, when};
use std::str::FromStr;
use std::sync::Arc;

/// Scenario state for locale-resolution scenarios.
#[derive(Default, ScenarioState)]
pub struct LocaleResolverContext {
    /// Locale the primary resolver answers before and after the merge.
    primary: Slot<LanguageIdentifier>,
    /// Locale the application read from merged configuration.
    configured: Slot<LanguageIdentifier>,
    /// Locale variables arranged for an environment scenario, in given order.
    variables: Slot<Vec<(String, String)>>,
    /// The last locale the scenario resolved.
    resolved: Slot<LanguageIdentifier>,
}

/// Provides a clean locale-resolution context for each scenario.
#[fixture]
pub fn resolver_context() -> LocaleResolverContext {
    LocaleResolverContext::default()
}

/// A locale named by a scenario, parsed as a language tag.
#[derive(Debug, Clone)]
struct LocaleCode(LanguageIdentifier);

impl FromStr for LocaleCode {
    type Err = anyhow::Error;

    /// Parse the placeholder as a language tag, naming a bad value.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        value
            .trim()
            .parse()
            .map(Self)
            .map_err(|_| anyhow!("{value:?} is not a language tag"))
    }
}

/// An environment variable name arranged for a scenario.
#[derive(Debug, Clone)]
struct VariableName(String);

impl FromStr for VariableName {
    type Err = anyhow::Error;

    /// Trim the placeholder and refuse a blank variable name.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let name = value.trim();
        ensure!(!name.is_empty(), "a locale variable name must not be blank");
        Ok(Self(name.to_owned()))
    }
}

/// A value arranged for a locale variable, kept exactly as written.
#[derive(Debug, Clone)]
struct VariableValue(String);

impl FromStr for VariableValue {
    type Err = anyhow::Error;

    /// Keep the placeholder verbatim: the interpreter decides what it means.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self(value.to_owned()))
    }
}

/// Override text passed to the resolver verbatim.
#[derive(Debug, Clone)]
struct OverrideText(String);

impl FromStr for OverrideText {
    type Err = anyhow::Error;

    /// Keep the placeholder verbatim: deciding whether it parses is the
    /// resolver's job, not the step's.
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self(value.to_owned()))
    }
}

/// Build the scenario's configured resolver from the arranged values.
///
/// The primary is rebuilt on each resolution so a scenario can resolve the
/// boot moment and then the merged moment against the same configured values
/// without depending on when the resolver was constructed.
fn configured_resolver(resolver_context: &LocaleResolverContext) -> Result<ConfigLocaleResolver> {
    let primary = resolver_context
        .primary
        .get()
        .ok_or_else(|| anyhow!("the primary locale must be arranged first"))?;
    let configured = resolver_context.configured.get();
    let primary: Arc<dyn LocaleResolver> = Arc::new(FixedLocaleResolver::new(primary));
    Ok(ConfigLocaleResolver::new(primary, configured))
}

#[given("the primary locale is {locale}")]
fn primary_locale(resolver_context: &LocaleResolverContext, locale: LocaleCode) {
    resolver_context.primary.set(locale.0);
}

#[given("the configured locale is {locale}")]
fn configured_locale(resolver_context: &LocaleResolverContext, locale: LocaleCode) {
    resolver_context.configured.set(locale.0);
}

#[when("the boot locale is resolved with configuration")]
fn resolve_boot_locale(resolver_context: &LocaleResolverContext) -> Result<()> {
    let resolved = configured_resolver(resolver_context)?.boot_locale();
    resolver_context.resolved.set(resolved);
    Ok(())
}

#[when("the merged locale is resolved without an override")]
fn resolve_merged_without_override(resolver_context: &LocaleResolverContext) -> Result<()> {
    let resolved = configured_resolver(resolver_context)?.merged_locale(None);
    resolver_context.resolved.set(resolved);
    Ok(())
}

#[when("the merged locale is resolved with override {explicit}")]
fn resolve_merged_with_override(
    resolver_context: &LocaleResolverContext,
    explicit: OverrideText,
) -> Result<()> {
    let resolved = configured_resolver(resolver_context)?.merged_locale(Some(&explicit.0));
    resolver_context.resolved.set(resolved);
    Ok(())
}

#[then("the resolved locale is {locale}")]
fn resolved_locale(resolver_context: &LocaleResolverContext, locale: LocaleCode) -> Result<()> {
    let expected = locale.0;
    let resolved = resolver_context
        .resolved
        .get()
        .ok_or_else(|| anyhow!("no locale has been resolved yet"))?;
    ensure!(
        resolved == expected,
        "expected the resolved locale to be {expected}, got {resolved}"
    );
    Ok(())
}

#[given("the locale variable {name} is {value}")]
fn locale_variable(
    resolver_context: &LocaleResolverContext,
    name: VariableName,
    value: VariableValue,
) {
    let mut variables = resolver_context.variables.get().unwrap_or_default();
    variables.push((name.0, value.0));
    resolver_context.variables.set(variables);
}

#[when("the boot locale is resolved from the environment")]
fn resolve_from_environment(resolver_context: &LocaleResolverContext) -> Result<()> {
    let variables = resolver_context.variables.get().unwrap_or_default();
    let mut env = MapEnv::new();
    for (name, value) in &variables {
        env.insert(name.as_str(), value.as_str());
    }
    let resolved = EnvLocaleResolver::new(Arc::new(env)).boot_locale();
    resolver_context.resolved.set(resolved);
    Ok(())
}
