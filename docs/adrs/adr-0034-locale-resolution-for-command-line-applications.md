# Architectural decision record (ADR) 0034: Locale resolution for command-line applications

## Status

Accepted. The crate ships `LocaleResolver` with `EnvLocaleResolver`,
`FixedLocaleResolver`, and `ConfigLocaleResolver`; environment detection is
opt-in, reads POSIX variables through `EnvSource`, and reports its decisions
through closed-vocabulary events.

## Date

2026-12-01.

## Context and problem statement

Every localizable command line has a chicken-and-egg problem: the requested
locale is itself a command-line flag, but a parse error in that flag must
already be translated. An application therefore chooses a locale twice. The
*boot* locale is resolved before any flag is read; the *merged* locale is
resolved after configuration has merged, so a flag or a configuration-file
value can take effect.

`ortho_config` offered no primitive for either moment. The `hello_world`
example carried the only implementation in this repository, consumers wrote
their own, and the implementations disagreed: Netsuke has a separate
normalizer, and the example itself treated `POSIX.UTF-8` as a language named
`posix`, rejected `C.UTF-8`, and rejected `de_DE@euro`. The design document
asked for the example's rules "exactly", which would have shipped those defects
as a contract.

The runtime that consumes a chosen locale, `ortho_l10n`, cannot own the choice:
ADR-0015 forbids it from depending on `ortho_config`, where the injectable
`EnvSource` lives, and leaves requested-locale policy outside it.

## Decision drivers

- Give applications one trait for both moments, usable as
  `Arc<dyn LocaleResolver>` because the next roadmap item holds it that way.
- Keep environment detection opt-in: no default, derive, or builder may
  construct an environment-backed resolver.
- Route every environment read through `EnvSource`, by exact name, with no
  enumeration and no new `std::env` call.
- Never let user-controlled text reach an event: every event field is a member
  of a closed vocabulary.
- Correct the example's POSIX interpretation rather than freeze it.
- Leave `ortho_l10n`, the derive output, and existing applications unchanged.

## Options considered

### Option A: Put the trait in `ortho_l10n`

Rejected. No runtime-only consumer exists, `ortho_l10n` cannot depend on
`EnvSource`, and moving the trait later behind a re-export would have been the
compatible direction anyway.

### Option B: A chain of sources returning `Option<LanguageIdentifier>`

Rejected. It makes a fallback indistinguishable from a deliberate choice and
abandons the approved boot and merged methods. It would also remove the need for
`ConfigLocaleResolver`, which the roadmap names.

### Option C: The approved trait and three resolvers (accepted)

`LocaleResolver: Send + Sync` with `boot_locale` and a provided
`merged_locale(&self, explicit: Option<&str>)`. `EnvLocaleResolver` reads POSIX
variables, `FixedLocaleResolver` fixes the boot locale, and
`ConfigLocaleResolver` composes a primary resolver with a locale read after the
merge.

## Decision outcome / proposed direction

### The trait stays infallible and open

`boot_locale` returns a `LanguageIdentifier`; `merged_locale` defaults to the
explicit override when it parses and to `boot_locale` otherwise. The trait is
not sealed: an application whose locale comes from elsewhere may implement it,
and should normally override only `boot_locale` so the override rules and the
rejection warning are preserved.

A resolver may answer differently on each call — one that re-reads a live
environment does — so a caller resolves the boot locale once per handle rather
than assuming two calls agree.

### POSIX interpretation

An environment value is trimmed, cut before the first `.` or `@`, and trimmed
again. A base of exactly `C` or `POSIX` means `en-US`; any other base is read
as a language tag under the byte check below. The variables are consulted in
the POSIX order `LC_ALL`, `LC_MESSAGES`, `LANG`; an unset, blank, non-Unicode,
or unrecognized value does not decide, so the next variable is consulted. No
variable naming a locale means `en-US`.

This deliberately differs from the example for `C.UTF-8`, `C@x`, `POSIX.UTF-8`,
`POSIX@x`, `de_DE@euro`, and `ja_JP .UTF-8`, each of which the example ignored
or misread. A `@modifier` is discarded, so `sr_RS@latin` becomes `sr-RS`;
mapping modifiers to scripts needs a table nobody has asked for, and the
limitation is documented.

### Overrides

An explicit override is trimmed and parsed with no POSIX suffix rules: a suffix
is environment syntax, not override syntax. A blank override is no override. An
unparsable one is also no override and emits one `locale.override_rejected`
warning that does not carry the text, because the user's stated intent is
discarded and the text is user data. This is a deliberate exception to the rule
that library calls stay quiet.

### Tag validation

Before parsing, the text must consist only of ASCII letters, digits, `-`, and
`_`. `unic-langid` accepts punctuation and control bytes in some subtags, and a
locale reaches catalogue paths, logs, and terminals downstream. Full RFC 5646
validation was rejected as out of proportion. Tags supplied through the typed
constructors are the caller's responsibility.

### Environment access

`EnvLocaleResolver::new` takes a `SharedEnvSource`; `from_process_env` is the
only process-backed constructor, and the type has no `Default`. Each
`boot_locale` call reads the source afresh and emits one `locale.boot_resolved`
debug event naming the deciding variable and whether it held a tag, a portable
name, or the fallback, plus one `locale.variable_ignored` debug event per
non-empty variable it skipped. An unset or blank variable is never reported.

## Known risks and limitations

- An image that exports `LC_ALL=C.UTF-8` makes a user who set only `LANG` get
  English. POSIX and gettext require it, the guide explains it, and the debug
  event names the deciding variable.
- A word that is not a language can shadow a later variable, because
  `unic-langid` accepts any 2, 3, or 5-to-8 letters: `LANG=japanese` is a
  locale. A list of real languages is out of scope.
- A `@modifier` that carries meaning is lost.
- `FluentLocalizer` selects catalogues by language subtag, so a resolver may
  return a locale with no catalogue. Handling that belongs to the boot
  localizer work, roadmap 11.3.2.

## Architectural rationale

The choice belongs in `ortho_config` because its inputs are configuration and
environment state, and the runtime belongs in `ortho_l10n` because it depends
on Fluent. Keeping the trait open preserves the application-as-authority rule
for libraries that cannot use the process environment. Closed event
vocabularies keep user text out of telemetry, and the injected `EnvSource`
keeps tests hermetic without process mutation.
