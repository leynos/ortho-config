# Unreleased migration notes

These notes describe changes merged after the published v0.12.0 release. They
are not part of any published crate yet; the next release will fold them into
its versioned migration guide.

## Re-check an override for missing-input help

The next release classifies three `clap` error kinds as display-only:
`DisplayHelp`, `DisplayVersion`, and
`DisplayHelpOnMissingArgumentOrSubcommand`. The localization pipeline never
substitutes a translated body for a display-only kind, so missing-input help —
the help `clap` prints when a required argument or subcommand is absent — stays
`clap`'s own text and keeps `clap`'s error exit status.

An application that overrode `clap-error-missing-subcommand` to restyle that
help no longer sees the override applied there. The identifier still translates
the `MissingSubcommand` kind, so keep the override if that diagnostic still
needs consumer copy. Missing-input help has no translated identifier of its own.

No other catalogue entry changes meaning: the three display identifiers are
never looked up, and every translated identifier in the
[user's guide](users-guide.md#translate-or-override-clap-parse-errors) keeps
its earlier behaviour.

## Enumerate the translated clap error kinds

The next release publishes its clap error inventory as data.
`ortho_config::CLAP_ERROR_IDS` lists every `clap::error::ErrorKind` this
release classifies, paired with an `ortho_config::ClapErrorTranslation` that is
either `Translated(identifier)` — the Fluent identifier a consumer override
targets — or `DisplayOnly`, the three kinds `clap` renders itself. Both are
exported from `ortho_config` and from `ortho_config::localizer`, so either path
works.

`ClapErrorTranslation` is `#[non_exhaustive]`: a match over it needs a wildcard
arm, so a later release can add an outcome without breaking your build.
Enumerate `CLAP_ERROR_IDS` rather than hard-coding identifiers when you build a
coverage test or a translator brief.

The inventory describes `clap_builder` 4.6.7, the version this workspace
resolves, and ships translated en-US text for 14 of its 17 kinds:
`InvalidValue`, `UnknownArgument`, `InvalidSubcommand`, `NoEquals`,
`ValueValidation`, `TooManyValues`, `TooFewValues`, `WrongNumberOfValues`,
`ArgumentConflict`, `MissingRequiredArgument`, `MissingSubcommand`,
`InvalidUtf8`, `Io`, and `Format`. The other three — `DisplayHelp`,
`DisplayVersion`, and `DisplayHelpOnMissingArgumentOrSubcommand` — are
display-only and are never looked up.

Four identifiers predate this matrix and keep their earlier spelling, so an
override catalogue written against an older release keeps resolving:
`clap-error-invalid-value`, `clap-error-unknown-argument`,
`clap-error-missing-argument` (for `MissingRequiredArgument`), and
`clap-error-missing-subcommand`. Every other translated row uses the spelling
that `clap-error-<kebab-cased kind>` derives.

A consumer that resolves a different `clap` release keeps this matrix. When
`clap` reports a kind the matrix does not list, localization first derives
`clap-error-<kebab-cased kind>` and looks that up; only when no catalogue
defines it — neither the embedded one nor an override — does the error keep
`clap`'s own text, with a warning event. See the
[pre-publication coverage gate](developers-guide.md#the-pre-publication-clap-coverage-gate)
and [ADR-0033](adrs/adr-0033-pre-publication-clap-coverage-gate.md) for how
the table stays bound to the resolved version.

## Adopt a locale resolver

The next release ships `LocaleResolver`, with `EnvLocaleResolver`,
`FixedLocaleResolver`, and `ConfigLocaleResolver`. Nothing constructs an
environment-backed resolver automatically and the type has no `Default`, so an
application that does nothing behaves exactly as before.

Adopt a resolver when the application must translate a parse error in the
locale the user asked for, or must apply a locale that is itself read from
configuration. The boot locale is resolved before parsing and the merged locale
after configuration merges. `EnvLocaleResolver::from_process_env` reads
`LC_ALL`, then `LC_MESSAGES`, then `LANG`, discards a codeset or `@modifier`
suffix, maps `C` and `POSIX` to `en-US`, and falls back to `en-US`; it skips a
value that names no locale. Because `LC_ALL` outranks `LANG`, a container
exporting `LC_ALL=C.UTF-8` selects English even when the user set only `LANG`.

Pass the merged locale to `merged_locale` as the override. An override is
trimmed and parsed as a language tag, and a blank or unparsable one counts as
no override; an unparsable one emits a warning that omits the text. An
application that promises JSON-only standard error must filter library events
or validate the flag first, for example with
`clap::value_parser!(ortho_config::LanguageIdentifier)`. That parser removes
the parse failure but not the resolver's byte restriction, so a typed tag bound
for a path, log, or terminal still needs the caller's own check.

A daemon, an embedded interface without a process environment, or a Windows
service should implement `LocaleResolver` against its own source of truth
rather than read the process environment. See
[Resolve the user's locale](users-guide.md#resolve-the-users-locale) and
[ADR-0034](adrs/adr-0034-locale-resolution-for-command-line-applications.md).
