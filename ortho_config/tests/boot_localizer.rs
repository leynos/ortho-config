//! Integration coverage for the boot-localizer factory and handle typestate.
//!
//! A command-line application resolves a boot locale, parses in it, merges
//! configuration and then either finalizes into a second snapshot or ends on
//! an early exit. These cases drive the public lifecycle through the crate
//! root: the outcome matrix, retained translators, override handling,
//! terminal reasons, abandonment, unwinding, replacement resolvers and the
//! clone/lookup/release property schedule.

#[path = "boot_localizer_cases/capture.rs"]
mod capture;
#[path = "boot_localizer_cases/completion.rs"]
mod completion;
#[path = "boot_localizer_cases/dispatch.rs"]
mod dispatch;
#[path = "boot_localizer_cases/outcomes.rs"]
mod outcomes;
#[path = "boot_localizer_cases/overrides.rs"]
mod overrides;
#[path = "boot_localizer_cases/property.rs"]
mod property;
#[path = "boot_localizer_cases/support.rs"]
mod support;
