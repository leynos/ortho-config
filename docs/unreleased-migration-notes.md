# Unreleased migration notes

These notes describe changes merged after the published v0.12.0 release. They
are not part of any published crate yet; the next release will fold them into
its versioned migration guide.

**The next release contains breaking changes, so it needs a breaking version
number.** The YAML parser upgrade changes how the re-exported parser options
are built and how some YAML documents load. See
[Construct YAML options](#construct-yaml-options) and
[Check YAML values that load differently](#check-yaml-values-that-load-differently).

## Declare numeric exit codes

Documentation IR 2.2 can now carry an `exit_codes` map on a command's `output`
block, mapping process statuses to declared exit-class names. The derive
accepts a repeatable `exit_code(code = 5, class = "…")` member beside
`exit_class`. Each code is an unsigned byte written as an unsuffixed decimal
literal; `0` maps only to a success class and positive codes only to failure
classes, a class may own several positive codes, and a number may appear once
per command. `class` must name a class declared by the same command's
`exit_class` entries.

On the wire the map is keyed by canonical decimal strings, with an object per
entry:

```json
"exit_codes": {
  "0": { "class": "success" },
  "5": { "class": "external_tool_failure" }
}
```

The member is omitted when empty and a missing member decodes to an empty map.
A JSON `null`, a non-canonical key such as `"02"`, `"+2"` or `" 2"`, a repeated
number — including an escaped spelling such as `"\u0032"` beside `"2"` — and an
entry that is not an object with a single string `class` member are all
rejected. Unknown members of an entry are ignored so a later version can extend
the record. Older documents without the member remain readable, and older
readers ignore it.

Code that builds `ortho_config::docs::OutputMetadata` or
`ortho_config::agent_context::OutputContract` with an exhaustive struct literal
must add `exit_codes` or use `..Default::default()`. The re-exported `ExitCode`
record has a single `class: String` member. Regenerate cached localized
artefacts without `--cache` or `--no-build` when upgrading, as with the earlier
documentation IR changes. See "Declare structured output and exit classes" in
the [user's guide](users-guide.md#declare-structured-output-and-exit-classes).

The two new library rules do not change any existing policy group or
`--check-agent-native` output.
`cargo_orthohelp::policy::rules::exit_codes::check_exit_codes` reports every
declared class with no code, including `success`, so an existing class list
without mappings starts producing `exit_code_missing` findings when a caller
enables the rule in `warn` or `deny` mode. `check_json_diagnostics` is a
caller-driven comparison over process status and framed failure records; it
owns no subprocess and adds no CLI behaviour. See "Lint exit-code taxonomy
metadata" in the
[user's guide](users-guide.md#lint-exit-code-taxonomy-metadata).

## Check file formats when disabling defaults

`serde_json` is now a required runtime dependency. Existing applications can
remove `serde_json` from the feature list or leave it as an empty compatibility
alias. With `default-features = false`, explicitly enable `toml` for TOML files
and unknown extensions, `json5` for JSON and JSON5, or `yaml` for YAML. Without
any format features, loading an existing file reports a disabled format.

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

## Build findings through constructors

`cargo_orthohelp::policy::PolicyResult` is now `#[non_exhaustive]` and carries
an additive `replacement` field, so a struct literal no longer compiles outside
`cargo_orthohelp`. Build findings with the constructor and attach the optional
parts with the builders:

```rust
use cargo_orthohelp::policy::{PolicyResult, PolicySeverity, SourceLocation};

fn main() {
    let finding = PolicyResult::new(
        "agent-context-command-summary",
        "missing_summary",
        PolicySeverity::Deny,
        "Declare a concise command summary.",
    )
    .with_location(SourceLocation {
        file: "src/cli.rs".to_owned(),
        range: None,
    })
    .with_replacement("summary");

    println!(
        "{} {:?}",
        finding.code,
        finding.replacement.as_deref()
    );
}
```

`new` leaves both optional fields absent. A literal that set `location` to
`Some(...)` must carry it across with `.with_location(...)`, because `new`
drops it; only the literals that passed `None` are reproduced exactly.

The attribute has a second consequence: an exhaustive pattern that names every
field of `PolicyResult` no longer compiles outside `cargo_orthohelp`, because
the struct may gain fields. Add `..` to such a pattern, or match the fields you
need:

```rust
fn summarize(finding: &PolicyResult) -> String {
    let PolicyResult { code, severity, .. } = finding;
    format!("{code} ({severity:?})")
}
```

`replacement` is canonical _usage_: its first whitespace-delimited token is the
canonical spelling and any remainder describes the value. The field is
defaulted and skipped when absent, so a report written by v0.12.0 deserializes
with `replacement = None`, a finding without one serializes exactly as before,
and `ORTHO_POLICY_REPORT_SCHEMA_VERSION` stays `"1"`.

The policy report is therefore wire-compatible rather than unchanged: a finding
that names a replacement serializes an additional `replacement` field, which a
consumer with a strict schema or a byte-exact fixture must account for.

`cargo_orthohelp::policy::ExceptionScope` is new and public. It is the one
place that decides whether an exception covers a finding, for every rule group
and the skill-manifest validator. A consumer that matches exceptions itself
should convert with `ExceptionScope::from(&exception)` or
`ExceptionScope::from_wire(&wire_exception)` and call `covers`, rather than
restating the scope and dash-normalization rules.

## Review the corrected vocabulary advice

Three corrections reach the skill-manifest validator, which shares the
off-policy table with the new vocabulary rule group:

- `--skip-confirmations` is advised towards `--force` rather than `--no-input`.
  `--no-input` means "never prompt, and fail if input is needed", so following
  the old advice would make a previously auto-confirming script start failing.
- The value an example _invokes_ is compared ignoring ASCII case, so an example
  using `--format Json` or `--format JSON` is advised towards `--json` exactly
  as `--format json` is. Skill validation reads the invocation, not the
  option's declared possible values: an example using `--format text` earns no
  advice even when the option also declares `json`, and a reference that only
  declares the option receives none either. The vocabulary rule group is
  different — it reads the declared values from agent context, so there
  `--format` is reported when the option declares `json`.
- `--format text` no longer earns advice. `--plain` is a plain-text fallback
  for when human formatting breaks machine use, not the canonical form of a
  text format.

No configuration schema changed. A consumer relying on the old advice sees
different message text in the `SkillValidationReport` that
`cargo_orthohelp::skill_validation::validate` returns, and different messages
in the `policy-report.json` of any rule group that reads the same table. An
exception added only to silence the `--plain` advice can be removed, but check
what else it covers first: a `format` flag exception covers every value, so a
manifest that also invokes `--format json` would start reporting that finding —
and could start failing under `deny` — once the exception is gone.

## Refresh clap choices

Documentation IR 2.2 fills the existing `possible_values` array for eligible
clap flags. See [the example](users-guide.md#lint-off-policy-verbs-and-flags).
Check consumers that require an exact version. Older 2.0 and 2.1 documents with
empty choices remain readable. Agent context and policy reports retain schema
version `1`.

An agent input can now have `value_type` equal to `enum` instead of a custom
name or `list`. Read `CliMetadata.multiple` in the IR to determine whether an
option repeats.

Use matching releases of the derive, library and tool. Regenerate localized IR,
agent JSON, man pages and PowerShell help without `--cache` or `--no-build`.
The new IR version separates cache keys, but a change outside fingerprinted
sources can leave a valid stale entry under the same key. Review vocabulary and
global option findings before enforcing deny mode. A visible `json` choice can
trigger advice, while a closed list excluding JSON can rule it out. Hidden
names and aliases remain undisclosed. Custom parsers need explicit metadata to
publish their choices.

## Configure per-rule severity levels

`cargo_orthohelp::policy::config::PolicyConfigMetadata` now accepts the
`policy.rules` table under `[package.metadata.ortho_config.policy]`. Each
quoted key is an exact stable rule identifier mapped to `"off"`, `"warn"` or
`"deny"`; unknown identifiers, codes, case or whitespace variants, non-string
levels, nested values and duplicate keys reject the whole table even in `off`
mode. See
[Agent-native policy checking](users-guide.md#agent-native-policy-checking) for
the full identifier inventory, the substitution and suppression semantics, and
the exit-status rule: a `deny` level in a `warn` run changes counts but exits
0, while a surviving deny row in an effective `deny` run exits 1 after the
report is written and emitted. A configured level can suppress a semantic
malformed-exception finding, but never a metadata parse failure. Upgrade
`cargo-orthohelp` before enabling `rules` in a shared manifest because older
tools reject the unknown key.

`PolicyConfigMetadata` no longer implements the lossy `From` conversions to
`PolicyConfig`. Library callers use the consuming `resolve()` to obtain
`(PolicyConfig, PolicyInputs)` and the borrowed `advertisement()` projection
when feeding agent context; levels and report-mode overrides deliberately stay
out of agent context. `PolicyInputs` stays `#[non_exhaustive]` and gains
`with_rule_levels` and `rule_levels()`; `RuleLevels` is constructed through
`RuleLevels::try_new` (returning `RuleLevelError` for unknown identifiers) or
deserialization. The four rule groups `check_behaviour`, `check_output`,
`check_vocabulary` and `check_global_options` now take a trailing
`&PolicyInputs` argument; pass `&PolicyInputs::default()` when no levels are
configured, or the inputs returned by `resolve()` so configured levels apply.
The report schema remains version 1.

## New vocabulary rule group

`cargo_orthohelp::policy::rules::vocabulary::check_vocabulary(context, mode)`
is new. It reads a compiled agent context and reports
`agent-native.vocabulary.noncanonical-verb` for a leaf command named `info` or
`ls`, and `agent-native.vocabulary.noncanonical-flag` for
`--skip-confirmations`, and for `--format` or `--output` declaring the value
`json`. Every finding names its canonical replacement.

The group is a library API, like `check_behaviour` and `check_output`; it is
not wired into `--check-agent-native`, which evaluates configuration only. See
"Lint off-policy verbs and flags" in the
[user's guide](users-guide.md#lint-off-policy-verbs-and-flags).

## Check configuration file sizes

Each configuration file, including each inherited file, must fit within 1 MiB
(1,048,576 bytes). Remove unnecessary padding or move shared settings into a
base file using `extends`, checking precedence after the split. For larger
files the loaders return `OrthoError::File` with an underlying
`std::io::ErrorKind::FileTooLarge`. The file-backed YAML provider reports the
limit through its Figment error.

## Construct YAML options

**This is a breaking change for code that builds
`ortho_config::serde_saphyr::Options` itself.** The re-exported `serde-saphyr`
moves from 0.0.6 to 2.2.0, where `Options` is non-exhaustive: a struct literal
such as `Options { strict_booleans: true, ..Options::default() }` no longer
compiles. Build it with the parser's macros instead. Rust 1.89 still supports
the library with and without the `yaml` feature.

```rust
use ortho_config::serde_saphyr;

let options: serde_saphyr::Options = serde_saphyr::options! {
    strict_booleans: true,
    budget: serde_saphyr::budget! { max_depth: 32 },
};
```

Applications using only the configuration loader need no new dependency. Deep
or heavily aliased documents may now exceed the
[parser limits](developers-guide.md#yaml-parser-limits).

## Check YAML values that load differently

The newer parser reads some documents differently. Merge keys change a result
without any error, so check them first. With `a` defining `x: 1` and `b`
defining `x: 2`:

```yaml
<<: [*a, *b]  # before: x is 2; now: x is 1, as the merge-key rules say
```

Then search YAML configuration files for the following spellings.

| Written in YAML                                          | Before                       | Now                              |
| -------------------------------------------------------- | ---------------------------- | -------------------------------- |
| one key in two sources of `<<`, or two `<<` keys         | the later value              | the earlier value, with no error |
| `1:` beside `"1":`                                       | a duplicate-key error        | the later value, with no error   |
| empty value, `~` or `null` for an `Option`               | the string `"~"` or `"null"` | no value, with no error          |
| empty value, `~` or `null` for a `String`                | the string `"~"` or `"null"` | an error                         |
| `010`, `007`, `00` or `09` for an integer                | an integer                   | an error: it reads as a float    |
| `1__000`, `_1`, `1_` or `0x_1F`                          | an integer                   | a string                         |
| `null`, `~` or an empty mapping key                      | the string key               | an error                         |
| flow mapping key over 1,024 characters                   | loaded                       | an error                         |
| `!!str`, `!!int` or `!!float` tag                        | ignored or rejected          | applied                          |
| tab after a colon; flow or quoted value on several lines | an error                     | loaded                           |

Table: YAML that loads differently after the parser upgrade, silent changes
first.

A null in a higher layer replaces the value below it, whether that value came
from a default or an inherited file: an `Option<String>` field becomes `None`,
and a plain `String` field reports an error. Remove the key to keep the lower
value.

For a numeric field, write the number without the leading zero, such as
`port: 80` instead of `port: 080`. For a text field, write `"null"` or `"~"` to
keep either as text, and quote them when they are mapping keys.

## Use the scoped schema-stack entry for handwritten collectors

`RequiredSchemaStack::enter_scoped` is a new runtime entry for recursive schema
composition. It admits the type before running the closure and restores the
complete prior chain when the closure returns, returns an error or unwinds, so
a handwritten collector can replace paired `enter` and `leave` calls with one
call. No action is required: manual `enter` and `leave` remain available for
existing collectors, which must still balance them on every exit.

Generated collectors, including those emitted by the `RequiredConfigSchema`
derive, now restore the caller's schema stack after a child fails, so a later
collection can reuse that stack. See
[the requirement-schema contract](users-guide.md#recover-from-missing-required-values)
for the collection workflow.

## Check deeply composed requirement schemas

The root and its active descendants can now span at most 64 types. If
`RequiredSchemaError::DepthExceeded` names a longer path, reduce nesting along
that path. Moving fields between siblings leaves the depth unchanged.
Handwritten collectors should propagate admission errors before visiting
children. A repeated ancestor still reports `CyclicSchema` at the limit.
