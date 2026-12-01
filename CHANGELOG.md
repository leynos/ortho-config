# Changelog

All notable changes to this project will be documented in this file.

## Unreleased

### Changed (configuration discovery)

- **Explicit configuration selectors fail closed.** A non-empty path named by
  `ConfigDiscoveryBuilder::env_var` is now a required candidate, as is any path
  added through `add_required_path`. `ConfigDiscovery::load_first` returns the
  aggregated error when a required candidate is missing, unreadable, malformed,
  uses a disabled format, cannot expand its `extends` chain, or is a relative
  selector the environment source cannot anchor, even when a later automatic
  candidate loads. Previously a selector value was optional, so a broken
  selected file was suppressed by a later successful candidate.
- **Empty required paths and non-Unicode selections fail closed too.** An empty
  path passed to `add_required_path` is reported as a required failure instead
  of being silently dropped, so a fallback can no longer stand in for a path
  that names no file. Selected paths are now read as spelled: a name that is
  not valid Unicode is opened natively rather than through a lossy
  replacement-character alias, which could otherwise load a different file and
  hide the required one. Malformed JSON5 and YAML files also report
  `OrthoError::File` with their path when composed through `compose_layers`,
  matching `load_first` instead of surfacing as `OrthoError::Merge`. Unset and
  empty selector values still select nothing, and automatic discovery
  candidates remain optional; this preserves the buffered-error policy for
  automatic discovery established for
  [#96](https://github.com/leynos/ortho-config/issues/96). Derived loaders
  already surfaced required errors from `compose_layers`, so they inherit the
  stricter selector policy. See
  [#437](https://github.com/leynos/ortho-config/issues/437) and
  [the discovery contract](docs/users-guide.md#handle-every-load_first-outcome).

### Changed (environment merging)

- **Nested environment keys deep-merge, and scalar/object conflicts fail.**
  `CsvEnv` now merges sibling nested variables under a shared parent instead of
  letting a later object replace an earlier one. A parent scalar paired with an
  object child returns a `figment::error::Error` that names the dotted path and
  both type names; previously the winner depended on enumeration order
  ([#440](https://github.com/leynos/ortho-config/issues/440)).

### Fixed (Windows injected paths)

- **Only `Path::is_absolute()` counts as complete for an injected working
  directory.** A drive-less rooted path such as `\config.toml` is now anchored
  to the injected directory's drive, UNC share, or verbatim prefix instead of
  the process's current drive, and a drive-relative path such as
  `C:config.toml` is dropped rather than handed to `Path::join`, which would
  have discarded the injected directory. Subcommand path discovery, which has
  no working directory to anchor against, now treats both shapes as unusable
  and moves on to the next rung of its home ladder. Unix-likes are unchanged:
  `/x` is absolute there
  ([#699](https://github.com/leynos/ortho-config/issues/699)). See
  [ADR-0029](docs/adrs/adr-0029-windows-path-shapes-in-injected-working-directories.md)
  and the
  [v0.12.0 migration guide](docs/v0-12-0-migration-guide.md#4-review-windows-path-shapes-on-an-injected-working-directory).

### Added (bounded `extends` resolution)

- **`extends` chains are bounded and resolved iteratively.**
  `ortho_config::MAX_EXTENDS_DEPTH` documents the maximum number of files in
  one chain (64). A deeper chain now fails with the new
  `OrthoError::ExtendsDepthExceeded { limit, chain }` variant, which names the
  limit and the chain resolved so far, instead of reading a potentially
  unbounded number of files. The bound is a file count, not a byte budget. Both
  the plain and the layered loaders walk the chain in a loop, so a long acyclic
  chain no longer risks the embedding process's stack. Cycle detection and
  ancestor-first layer ordering are unchanged: a repeat among the files the
  walk has already admitted, including one detected at the depth limit, is
  still reported as `CyclicExtends`. A loop whose closing edge would only be
  reachable through more files than the limit permits is reported as the depth
  error instead, because the extra file is rejected before its `extends` value
  is read ([#439](https://github.com/leynos/ortho-config/issues/439)).

### Added (CLI spelling opt-outs)

- **`cli_long = false` and `cli_short = false` withhold a derived flag.** The
  documentation metadata describes only the flags that exist, so a handwritten
  parser is not misrepresented by the kebab-cased long name and first-letter
  short name the derive used to invent. The opt-out is accepted in the flat
  keys and in the nested `cli(long = …)` and `cli(short = …)` forms, and a
  disabled spelling claims neither a reserved name nor a short letter.
  Disabling both spellings is equivalent to `skip_cli`, except on a root
  `config_path` field, which must keep one spelling because discovery reads the
  parsed argument unconditionally: the field keeps its environment and file
  metadata and the parser carries no argument for it. `cli_long = true` and
  `cli_short = true` are rejected with a diagnostic that points at omission as
  the way to derive the spelling
  ([#631](https://github.com/leynos/ortho-config/issues/631)).

### Changed (nested `cli(...)` keys)

- **An unknown key inside `cli(...)` is now a compile error.** The group
  accepts only `long`, `short`, `value_name`, and `hide_in_help`. Previously a
  near miss such as `cli(no_short)` was accepted and discarded, so an author
  who guessed at an opt-out spelling believed it had taken effect while the
  derived flag was still emitted. The diagnostic names the accepted keys. The
  top-level `#[ortho_config(...)]` namespace keeps its forwards-compatible
  discard. See section 6 of the
  [v0.12.0 migration guide](docs/v0-12-0-migration-guide.md#6-correct-nested-cli-keys-and-review-cli-spellings)
  ([#631](https://github.com/leynos/ortho-config/issues/631)).

### Fixed (root type validation)

- **Bridge source injection through `root_type`.** `cargo-orthohelp` now
  parses `--root-type` and `package.metadata.ortho_config.root_type` as a
  restricted type path before splicing the value into generated bridge source.
  An optional leading `crate::` is rewritten to the package crate name.
  Generics, tuples, references, qualified self types, global paths, a bare
  `crate`, a leading `self`, `super`, or `Self`, `crate`, `self`, `super`, or
  `Self` in any later segment, and statement- or expression-shaped values are
  rejected with an `InvalidRootType` diagnostic instead of being compiled and
  run ([#430](https://github.com/leynos/ortho-config/issues/430)).

### Fixed (roff escaping)

- **Roff escaping (breaking for library callers):** Encode every untrusted
  metadata value for the roff slot it lands in. A package name, localized
  heading, link, or free-form `--man-date` value carrying a line break could
  start a roff request line of its own in the generated man page, and the NAME
  and SYNOPSIS command names were written without escaping. `.TH`, `.SH` and
  `.SS` arguments now collapse CR and LF to a space, `.BR` cross-references,
  `.UR` targets and the NAME and SYNOPSIS command names are encoded as single
  escaped tokens, with a literal backslash written as the `\(rs` glyph because
  a macro argument is interpreted once more than body text. Body text treats a
  lone CR as a line break and neutralizes the first character of every line.
  All three encoders also drop the control characters groff deletes while
  reading, which would otherwise hide a leading `.` or `'` and let the request
  run. The public `roff::escape::escape_macro_arg` helper is renamed to
  `escape_quoted_arg`, and `escape_unquoted_arg` is added for bare macro
  tokens. Those two encoders, `escape_text`, `bold` and `italic` now take
  `impl Into<RawText<'_>>` instead of `&str`: `&str` and `&String` call sites
  are unchanged, but a reborrow that relied on deref coercion, such as
  `&Box<str>`, `&Arc<str>` or `&Cow<'_, str>`, must be dereferenced first
  (`value.as_ref()`). `RawText` names the untrusted input boundary
  ([#435](https://github.com/leynos/ortho-config/issues/435)).

## [0.11.0] - 2026-11-15

### Deprecated (test helpers)

- **The process-mutating helpers in `ortho_config_test_helpers` are
  deprecated.** `env::set_var`, `env::remove_var`, `env::lock`, `env::scope`,
  `env::scope_with`, `env::scope_from_iter`, `env::with_lock`, the
  `EnvVarGuard`, `EnvVarLock` and `EnvScope` types, and `cwd::set_dir` with
  `CwdGuard` now warn. Changing the process environment or working directory
  forces every test in the binary to serialize, which leaves runner cores idle.
  Inject a `MapEnv` (pinning the directory with `MapEnv::with_current_dir`) and
  call the `_with_env` loaders, or run a process-backed code path in a child
  process. They will be removed in a later release; see the
  [v0.11.0 migration guide](docs/v0-11-0-migration-guide.md).
- **ortho-config's own tests no longer change process-wide state.**
  `clippy.toml` disallows `std::env::set_var`, `std::env::remove_var` and
  `std::env::set_current_dir`; the deprecated helpers carry the only remaining
  `#[expect(clippy::disallowed_methods)]` sites.

### Added (environment injection)

- **The injected environment now carries the working directory.**
  `EnvSource::current_dir` is a defaulted method that reads the process working
  directory, so existing sources and callers are unchanged. `MapEnv` gains
  `with_current_dir` to pin it, and the derived loaders resolve the implicit
  project root through it. A test can therefore load project files from a
  temporary directory without changing the process's own.
- **Single-environment entry points.** `OrthoConfig::load_from_iter_with_env`,
  the generated `compose_layers_from_iter_with_env` and
  `load_with_profile_from_iter_with_env`, and
  `SubcmdConfigMerge::load_and_merge_with_env` and
  `load_and_merge_with_matches_with_env` take one `Arc<E>` that backs both the
  discovery and merge layers. They wrap the existing `_with_sources` methods.
  See
  [the users' guide](docs/users-guide.md#use-one-environment-and-inject-the-working-directory).
- **Relative paths the source names resolve against its working directory.** A
  relative config-path selector, `XDG_CONFIG_HOME` or `HOME` in derived
  discovery is resolved against the injected working directory rather than the
  process's, and is dropped when the source cannot report one; the selector
  telemetry reports that as the bounded state `dropped`. In subcommand path
  discovery a relative or empty `HOME`, `USERPROFILE`, or platform fallback
  counts as unset. A failed working-directory lookup makes the subcommand
  `_with_env` loaders return a validation error instead of falling back to `.`.
  For the process source nothing changes. Drive-less rooted Windows paths are
  kept as written; see
  [issue 699](https://github.com/leynos/ortho-config/issues/699).

### Changed (internal)

- **Lint refactor for the macro-aware complexity rule.** About fifty functions
  in the derive parsers, the artefact-lock code, `cargo-orthohelp`, and the
  tests were split into named helpers so the rolling Whitaker suite's
  `bumpy_road_function` rule passes. Behaviour is unchanged.

### Added (renderer metadata)

- **Dual-renderer metadata (roadmap 7.2.2).** Commands can now declare how they
  render, not just what they do, through a sibling `renderer(...)` attribute
  with independent `human(...)` and `machine(...)` groups. Each group can state
  support, terminal sensitivity, closed-stdin behaviour, colour, emoji,
  progress, pager, width, accessibility, plain-output availability, the stdout
  and stderr content categories, and which output fields may be localized. The
  declaration flows into documentation IR and, through the `cargo-orthohelp`
  bridge, into agent context as a `renderer` object. Nothing is inferred from
  command names, flags, terminal detection, or locale, and a subcommand does
  not inherit its parent's declaration. Commands that declare nothing keep
  their previous observable behaviour: human output supported, machine output
  not. See [ADR-0016](docs/adrs/adr-0016-dual-renderer-metadata-surface.md) and
  [the user's guide](docs/users-guide.md#declare-how-a-command-renders-its-output).

### Added (structured output metadata)

- **Explicit structured-output declarations (roadmap 7.2.3).** Commands can now
  declare their output contract through a sibling `output(...)` attribute:
  whether a `--json` capability is claimed, the purpose of the normal
  successful result on stdout (`data`, `path`, `summary`, or `none`), whether
  stderr carries diagnostics, and the documented exit classes in declaration
  order. The declaration flows into documentation IR and, through the
  `cargo-orthohelp` bridge, into agent context as an `output` object with a
  tolerant `unknown` stdout fallback. Nothing is inferred: an omitted block
  stays omitted, an explicit `supports_json = false` stays distinguishable from
  an undeclared capability, and a subcommand does not inherit its parent's
  record. `cargo_orthohelp::policy::rules::output::check_output` reports
  `agent-native.output.json-missing` for a data command that does not claim
  JSON support. Deriving runtime output (7.2.4) and mapping classes to process
  statuses (7.2.5) are not part of this change. See
  [ADR-0023](docs/adrs/adr-0023-explicit-structured-output-declarations.md) and
  [the user's guide](docs/users-guide.md#lint-declared-structured-output).
- `cargo-orthohelp` documents its normal-completion process statuses: `0` for
  success including `--help` and `--version`, `1` for a runtime failure
  including a deny-mode policy violation, and `2` for Clap's usage rejection.
  No diagnostic field carries them; a positive `summary.deny` count
  distinguishes a policy denial from any other failure.

### Changed (missing required values)

- **Enumerated missing-value errors replace Serde's first-missing-field error
  (roadmap 7.3.1).** A derived load that previously failed with a merge or
  deserialization error naming one field now returns
  `OrthoError::MissingRequiredValues`. Code that matched a deserialization
  error to detect absence must match the new variant. Presence semantics are
  unchanged: a present `null`, an empty collection, and an explicit value all
  still count as supplied. See
  [the migration guide](docs/v0-11-0-migration-guide.md#13-match-the-enumerated-missing-value-error).

### Added (missing required values)

- **Enumerated missing-value diagnostics (roadmap 7.3.1).** A load that reaches
  the merged value with required keys absent now returns
  `OrthoError::MissingRequiredValues` with every absent key in declaration
  order, instead of stopping at the first field Serde notices. Each entry lists
  the command-line flags, environment variables, and file keys the real loader
  accepts for that key, so a caller can recover from one diagnostic. Renamed
  keys, `skip_cli` fields, and nested leaves advertise only the routes that can
  actually populate them, and an object-shaped requirement is rendered as a
  file table. The payload carries key paths and routes, never configuration
  values, so rendering it cannot leak a secret. Enumeration covers declared
  fields whose requiredness is decidable from attribute metadata; a required
  leaf inside an unmarked `#[serde(flatten)]` payload, a custom `Deserialize`,
  or an enum payload still fails through Serde's own error. Child types take
  part in nested composition through two complementary steps: derive
  `RequiredConfigSchema` on the child, and mark the parent field
  `#[ortho_config(nested)]`, adding `skip_cli` when the object type has no clap
  value parser for the generated argument. The marker describes the parent
  field, and `skip_cli` is needed because the CLI builder emits an argument for
  every field it does not skip. A selected subcommand is covered as well, and
  its report names that command's `PREFIX_CMDS_<NAME>_<FIELD>` variables and
  `[cmds.<name>]` file paths, so the advertised spellings are the ones the
  loader really reads; only the selected variant contributes requirements.
  These loaders never run the declaring type's generated defaults struct, so a
  declared default does not excuse absence; the matches-aware entry points do
  seed the figment with the type's own `Default`, and a value that seed
  serializes counts as supplied. Enumeration needs a merged document JSON can
  represent: when the selected-subcommand projection cannot express the
  document, the loader falls back to the raw extraction, reports Serde's first
  missing field, and still accepts every configuration that loads without the
  enumeration. The library never exits; callers decide how to present the
  report. See
  [ADR-0024](docs/adrs/adr-0024-enumerate-missing-required-values.md), [ADR-0025](docs/adrs/adr-0025-enumerate-missing-values-for-selected-subcommands.md),
  and
  [the user's guide](docs/users-guide.md#recover-from-missing-required-values).

### Changed (source compatibility)

- **Breaking for struct-literal construction:** documentation IR
  (`ortho_config::docs::DocMetadata`) and the mirrored
  `cargo_orthohelp::schema::DocMetadata` gained a `renderer` field and an
  `output` field, and the localized IR used for per-locale artefacts carries
  both through. Code that assembles these documents by struct literal must name
  `renderer: None` and `output: None`; `AgentCommand` consumers must supply
  `renderer: RendererContract::default()` and `output: None`, because the type
  does not implement `Default`. Both fields are `#[serde(default)]`, and what
  each layer omits differs: `output` is omitted when absent on both layers, and
  `renderer` is omitted from `DocMetadata` when absent, but
  `AgentCommand::renderer` is a plain `RendererContract` that is always
  serialized. The wire contract therefore stays additive: JSON without either
  key still deserializes, wire version 1 and documentation IR 2.0 are
  unchanged, and no existing field changed shape, spelling, ordering, or
  null-versus-omission rule. Applications that only derive their configuration
  and read agent context need no change. This is a Rust source break, not a
  JSON compatibility break; see the
  [v0.11.0 migration guide](docs/v0-11-0-migration-guide.md) for the exact
  edits and roadmap 13.1 for the constructor-based remedy.
- **Breaking for generic callers:** the four `load_and_merge_subcommand_for*`
  helpers, and the matching `SubcmdConfigMerge` methods, now also bound their
  type parameter by `RequiredConfigSchema`. A type that derives `OrthoConfig`
  already satisfies the bound, because that derive emits the schema
  implementation; a handwritten `OrthoConfig` implementation, or a generic
  wrapper that forwards these helpers, must add the bound, deriving
  `RequiredConfigSchema` on the type where needed. See
  [the migration guide](docs/v0-11-0-migration-guide.md#14-adopt-nested-requirement-schemas-or-widen-your-own-helpers)
  for the exact edits.

### Added (profile redaction)

- **Profile field redaction (roadmap 9.1.2).** A field declared
  `#[ortho_config(profile_field = "secret")]` or
  `profile_field = "reference_only"` keeps its public descriptor while the
  value-bearing metadata that would publish it is removed before any artefact
  leaves the process: the default, the field's own examples, CLI
  `possible_values`, nested enum members, and, once any field in a tree is
  protected, every command-level example. `DocMetadata::redacted_for_output`
  owns the rule, and the derive, the `cargo-orthohelp` pipeline, the generated
  bridge, and the agent-context bridge all apply it. Agent context gains sorted
  `profiles.redaction` records and a names-only `profiles.available_names`
  catalogue, and the bridge cache key carries the `profile-redaction-v1` salt
  so entries written under an older policy are never reused. Loading is
  unaffected: a protected value still resolves from a flag, the environment, a
  file, or a profile. `FieldMetadata` gained a `profile_field` field, so struct
  literals must name it; see
  [the v0.11.0 migration guide](docs/v0-11-0-migration-guide.md#15-optionally-protect-a-fields-value-from-published-documentation)
  and
  [the users' guide](docs/users-guide.md#keep-profile-values-out-of-generated-documentation).

### Removed (test helpers)

- **Breaking for `ortho_config_test_helpers` users:** the `figment` module
  (`with_jail` and `figment_error`) is gone, along with the crate's `figment`
  dependency. Migrate each caller to an injected environment: back the
  derive-generated `load_from_iter_with_sources` or
  `compose_layers_from_iter_with_sources` with a `MapEnv`, and name the
  configuration file with an absolute `CONFIG_PATH` selector in the discovery
  source. Nothing then needs a jail, a working-directory change, or a
  process-environment write. See
  [the users' guide](docs/users-guide.md#resolve-discovery-and-merging-without-process-state).

## [0.10.0] - 2026-10-24

_Applications upgrading from 0.9 should follow the
[v0.10.0 migration guide](docs/v0-10-0-migration-guide.md)._

### Changed

- **Breaking:** Retype `AgentContext.profiles` from `SupportDeclaration` to
  `ProfilesDeclaration`. A struct literal or pattern that named the old type no
  longer type-checks, so consumers must update the `profiles` value itself —
  for example by constructing it with `ProfilesDeclaration::unsupported()` or
  `ProfilesDeclaration::supported()`. Those constructors protect _future_ field
  additions, not the retype. The wire JSON for non-opted-in applications is
  unchanged: the unsupported case still serializes as `{ "supported": false }`
  ([#537](https://github.com/leynos/ortho-config/pull/537)).
- **Breaking:** Bump documentation IR to 2.0. Generated default localization
  identifiers now use mounted command paths, so Fluent catalogues keyed on the
  earlier dotted forms must be re-keyed; the migration guide lists the new
  shapes ([#536](https://github.com/leynos/ortho-config/pull/536)).
- Generated boolean CLI flags now accept an optional `=<BOOL>` value, so
  `--flag=false` supplies an explicit `false` that clears a `true` from a
  configuration file or environment variable. The bare `--flag` spelling still
  means `true`, and omitting the flag still leaves the field absent so lower
  layers win. The documentation IR reports the new surface through
  `CliMetadata.value_optional`, included in documentation IR version 2.0. The
  roff renderer prints the `--flag[=BOOL]` form, joining the placeholder to the
  flag so it cannot be misread as the invalid `--flag =BOOL` spelling, and
  PowerShell help explains the optional value in prose
  ([#444](https://github.com/leynos/ortho-config/issues/444)).
- Emit compact agent-context JSON to stdout for `--format agent-context` and
  `--format all`, and compact policy-report JSON for `--check-agent-native`,
  while retaining both JSON artefacts. When policy checking and an explicit
  generator format are combined, the policy report is the sole JSON document on
  stdout ([#329](https://github.com/leynos/ortho-config/issues/329)).
- Build the `cargo-orthohelp` documentation bridge from private,
  per-invocation inputs into the selected package's Cargo target, under a
  cross-process file lock, and run a private snapshot of the resulting
  executable, so concurrent invocations no longer share mutable bridge files.
  The nested build now receives an explicit environment allow-list: Cargo's
  wrappers, job limits, warning flags, coverage settings, target-specific
  linker and `RUSTFLAGS` settings, and credential-free proxy and registry index
  locations still pass through, while other application variables do not.
  Rendered build diagnostics are capped at 1 MiB, with truncation marked
  ([#607](https://github.com/leynos/ortho-config/pull/607)).
- Migrate the behavioural suites from `rstest-bdd` 0.5.0 to 0.6.0. The runtime,
  macro, pattern and policy crates move together, and the newly non-optional
  `rstest-bdd-harness` crate enters `Cargo.lock` as a transitive dependency of
  `rstest-bdd-macros`. The existing `compile-time-validation` and
  `strict-compile-time-validation` settings are unchanged. No step definition,
  feature file or scenario needed editing; the 0.6.0 changes are additive for
  this repository's usage and are covered by a new regression module. See
  [the migration guide](docs/rstest-bdd-v0-6-0-migration-guide.md) and
  [the documentation provenance record](docs/rstest-bdd-doc-provenance.md)
  ([#600](https://github.com/leynos/ortho-config/pull/600)).
- Remove the remaining fixture `#[path]` attributes by moving the
  `cargo-orthohelp` PowerShell fixture under `tests/golden/` and restructuring
  the BDD support modules around top-level integration-test entry points
  ([#292](https://github.com/leynos/ortho-config/issues/292)).

### Added

- Add opt-in profile support (`#[ortho_config(profiles)]`, roadmap 9.1.1):
  `[profile.<name>]` config tables, a first-class profile merge layer between
  the file and environment tiers, stateless `--profile`/`<PREFIX>PROFILE`
  selection, structured unknown/invalid/reserved profile errors, and the
  `load_with_profile()` entry point returning `ProfileLoadOutcome`
  ([#537](https://github.com/leynos/ortho-config/pull/537)).
- Add `ProfilesDeclaration` and `ProfileSelectionContract` to the
  agent-context schema and the matching `DocMetadata.profiles` IR field
  ([#537](https://github.com/leynos/ortho-config/pull/537)).
- Add an integration test pinning that a non-Unicode `<PREFIX>PROFILE` selector
  fails a process-backed profile load with an encoding diagnostic, rather than
  silently loading the unprofiled configuration
  ([#537](https://github.com/leynos/ortho-config/pull/537)).
- Add opt-in scoped configuration discovery: with
  `automatic_mode = "stack_scopes"`, the generated loader merges system, user,
  and project configuration files in precedence order instead of stopping at
  the first file found. Explicit CLI and environment selectors still choose a
  single file. The default `first_wins` behaviour is unchanged
  ([#318](https://github.com/leynos/ortho-config/issues/318)).
- Add source-injected loading entry points — `load_from_iter_with_sources`,
  `compose_layers_from_iter_with_sources`, `load_and_merge_with_sources`, and
  `load_globals_and_merge_selected_subcommand_with_sources` — so tests and
  embedding applications can supply files and an environment map instead of
  mutating process state. The process-backed methods are unchanged
  ([#452](https://github.com/leynos/ortho-config/issues/452)).
- Let `#[ortho_config(cli_default_as_absent)]` fields infer their default from
  a supported clap `default_value`, replaying it through clap's own parser
  (delimiters and enum case handling included), so the default no longer needs
  restating in `#[ortho_config(default = ...)]`. Unsupported shapes are
  rejected at compile time
  ([#290](https://github.com/leynos/ortho-config/issues/290)).
- Add `ortho_config::cargo::external_subcommand`, which wraps a hand-built
  `clap::Command` in the Cargo external-subcommand shape so both `cargo <name>`
  and `cargo-<name> <name>` invocations parse without duplicated parser setup
  (roadmap 8.3.1, [#419](https://github.com/leynos/ortho-config/pull/419)).
- Add the `ortho_l10n` crate, a standalone Fluent localization runtime carrying
  `Localizer`, `FluentLocalizer` and its builder, the formatting-issue
  reporter, the embedded English and Japanese catalogues, and the fallible
  message-identifier convention, without configuration discovery, the derive
  macros, Figment, or Clap. `ortho_config` re-exports the same types, so
  existing imports keep working
  ([#617](https://github.com/leynos/ortho-config/pull/617)).
- Add behavioural metadata for non-interactive execution and mutation
  boundaries (roadmap 7.2.1): the struct-level
  `#[ortho_config(behaviour(interaction = …, mutation = …, bypass = …,
  dry_run = …))]`
  derive attribute, carried into the documentation IR and the agent-context
  `interaction_mode`, `mutation_effect`, `bypass_flag`, and `dry_run_flag`
  fields without an agent-context schema version bump; and the
  `cargo_orthohelp::policy::rules::behaviour` rule set, which reports
  `agent-native.behaviour.*` findings for destructive commands that lack an
  approved bypass, interactive commands that lack a bypass, bypasses that match
  no declared input, and undeclared metadata. Undeclared behaviour stays
  `unknown`; no semantics are inferred from command names or flags
  ([#564](https://github.com/leynos/ortho-config/pull/564)).
- Add an opt-in agent-native policy configuration
  (`cargo orthohelp --check-agent-native`, roadmap 7.1.1):
  `[package.metadata.ortho_config.policy]` metadata table with `off`, `warn`,
  and `deny` modes and explicit project exceptions; a machine-stable
  `policy-report.json` (schema version 1) carrying `mode`, `results`, `summary`,
  `exceptions`, and a canonical `vocabulary` block; and the `--policy-mode`
  report override (requires `--check-agent-native`)
  ([#416](https://github.com/leynos/ortho-config/pull/416)).
- Add the canonical agent-native vocabulary defaults
  (`cargo_orthohelp::policy::vocabulary`) as a single source of truth shared by
  the agent-context verb mapper and the 7.1.2 lint seam
  ([#416](https://github.com/leynos/ortho-config/pull/416)).
- Add the additive `exceptions` field to the agent-context `AgentPolicy` wire
  schema (serde-defaulted; carries kind, name, and optional command scope, not
  reasons) ([#416](https://github.com/leynos/ortho-config/pull/416)).
- Add `OrthoConfigLocalization` derive constants, compile-time normalized
  argument-id collision diagnostics, and opt-in identifier artefact emission
  ([#536](https://github.com/leynos/ortho-config/pull/536)).
- Add the [v0.10.0 migration guide](docs/v0-10-0-migration-guide.md), and
  restructure the README and user's guide around newcomer on-ramps, with
  sections on CLI localization and agent-native schema usage. Every example in
  the README, user's guide, and migration guide is now compiled, run, or parsed
  by the test suite
  ([#459](https://github.com/leynos/ortho-config/pull/459), [#462](https://github.com/leynos/ortho-config/pull/462)).

### Fixed

- **Breaking:** Keep the generated CLI layer when an explicit command-line
  value happens to equal the struct default. The layering guard compared the
  whole sanitized CLI object against the whole defaults object and skipped the
  CLI layer when they matched, so an explicit `--flag=false` or `--port 8080`
  that restated its own default was discarded whenever the command line covered
  every defaulted field, and a lower-precedence file or environment value
  silently won. The guard now asks clap's per-argument `value_source`, which
  reports the command line independently of the parsed value
  ([#444](https://github.com/leynos/ortho-config/issues/444)).
- Let `#[ortho_config(cli_default_as_absent)]` compile in crates that do not
  declare their own `serde_json` feature. The derive emitted a
  `#[cfg(feature = "serde_json")]` guard, which tested the calling crate's
  features rather than OrthoConfig's; the derive now emits the implementation
  without a feature test
  ([#620](https://github.com/leynos/ortho-config/pull/620)).
- Merge a layer list that supplies no values without failing on a `Null`
  accumulator. The generated declarative state seeds its accumulator with
  `serde_json::Value::default()`, which is `Null`, and `merge_layer` skips
  empty maps, so `merge_from_layers([])` and a prefixed all-optional
  configuration with no file or environment values reached `finish` with the
  accumulator still `Null`, and failed with
  `invalid type: null, expected struct`. Those cases now yield all-`None`
  fields. Required fields are unaffected: a struct with a required field still
  reports `missing field` rather than silently defaulting
  ([#444](https://github.com/leynos/ortho-config/issues/444)).
- Generate `compose_layers` and `compose_layers_from_iter` with
  `#[allow(dead_code, ...)]` rather than `#[expect(dead_code, ...)]`, so
  downstream `build.rs` files no longer need to allow
  `unfulfilled_lint_expectations`. See
  [the clap-mangen to cargo-orthohelp migration guide](docs/clap-mangen-cargo-orthohelp-migration-guide.md)
  for removing the remaining build-script suppressions
  ([#273](https://github.com/leynos/ortho-config/issues/273)).
- Resolve the Rust 1.99 beta Clippy lints across the workspace —
  `assert_is_empty`, `trivially_copy_pass_by_ref`, `byte_char_slices`,
  `string_lit_as_bytes`, and the byte-order lints — by changing the code rather
  than suppressing the lints, and extend the advisory `clippy-beta` job to
  Windows, where `cfg(windows)` code a Linux-only leg never compiles had been
  reaching the beta channel unseen
  ([#489](https://github.com/leynos/ortho-config/pull/489)).
- Raise the documentation tests' subprocess bound from 600 s to 956 s. The
  child is a nested `cargo run` paying a cold build, and on a developer host
  that build shares the machine's compiler pool; three local runs of unchanged
  code took 588.0 s, 593.6 s and 600.5 s, the last killed at the old bound
  while the same test takes 56.5 s on a `build-test` runner
  ([#489](https://github.com/leynos/ortho-config/pull/489), [#607](https://github.com/leynos/ortho-config/pull/607)).

## [0.9.1] - 2026-09-04

_This release published `cargo-orthohelp` only; the other crates stayed at
0.9.0._

<!-- markdownlint-disable-next-line MD024 -->
### Added

- Bump `cargo-orthohelp` to 0.9.1, the first version whose crates.io release
  carries binstall metadata and prebuilt archives. The rest of the workspace
  stays at 0.9.0.
- Publish prebuilt `cargo-orthohelp` release archives with `.sha256` sidecars
  for `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`,
  `x86_64-apple-darwin`, `aarch64-apple-darwin`, and `x86_64-pc-windows-msvc`,
  and declare `[package.metadata.binstall]` so
  `cargo binstall --disable-strategies compile cargo-orthohelp` installs them
  instead of compiling from source (closes #479).
- Add `scripts/release_archive.py` and `scripts/verify_release_archives.py`,
  covered by `scripts/tests/test_release_archive.py`,
  `tests/workflow_contracts/release_workflow_test.py`, and a pull-request
  packaging dry run on Linux, macOS, and Windows.

<!-- markdownlint-disable-next-line MD024 -->
### Changed

- Adopt `sha2` 0.11 in `cargo-orthohelp` and render cache digests through a new
  crate-internal lowercase hexadecimal encoder, because `sha2` 0.11 returns
  `hybrid_array::Array<u8, _>` from `finalize`, which no longer implements
  `core::fmt::LowerHex`. Rendered cache keys are unchanged, so existing cache
  directories remain valid (closes #400).

## [0.9.0] - 2026-08-12

_Entries were not separated by release before this version, so this section
also records changes first published in 0.8.0 and earlier._

<!-- markdownlint-disable-next-line MD024 -->
### Added

- Support dependency aliasing via `#[ortho_config(crate = "...")]`
  attribute on `OrthoConfig` and `SelectedSubcommandMerge` derive macros
  (closes #291).
- Re-export `figment`, `uncased`, `xdg`, and optional format parsers to
  simplify dependency graphs for consumers.
- Forward `json5`, `yaml`, and `toml` feature flags to
  `ortho_config_macros`, so macros compile with matching support.
- Introduce the `#[ortho_config(discovery(...))]` attribute to customize config
  discovery (filenames, environment overrides, and the generated CLI flag) and
  expose the new flag in the `hello_world` example.
- Add the `OrthoConfigSubcommandDocs` trait and derive so subcommand enums can
  emit per-variant documentation metadata.
- Populate recursive `DocMetadata.subcommands` values from `OrthoConfig`
  structs that hold a `#[command(subcommand)]` field.
- Add behavioural fixtures and step definitions covering nested subcommand
  trees (`ortho_config/tests/features/docs_ir_nested.feature`).
- Add renderer compatibility tests and `insta` golden snapshots for populated
  nested-subcommand `DocMetadata`
  (`cargo-orthohelp/tests/golden/nested_subcommand_snapshots.rs`).
- Add `SkillManifest`, `SkillCommandRef`, and the
  `AgentContext.skill_manifests` field for declaring downstream skill manifests
  in agent context (roadmap item 6.3.1).
- Add the public `LocalizedParse` blanket trait so any `clap::Parser` can
  parse arguments with localized command metadata and parse errors.
- Add the public `parse_localized_command` helper for applications that need
  to parse an already-localized `clap::Command` with a custom message-id base.
- Introduce the `EnvSource` trait so configuration discovery reads the
  environment through an injectable seam instead of ambient `std::env` calls;
  add `MapEnv` and `process_env_source()`, and the
  `ConfigDiscoveryBuilder::env_source(...)` method to inject a source. The
  default remains the live process environment, so existing callers are
  unaffected (closes #410).
- Emit structured `tracing` events at each configuration-discovery decision
  point (source selection, selector resolution, XDG/Windows/home resolution,
  attempt/candidate/outcome), drawn from a closed vocabulary that never carries
  environment values, paths, or file contents. A successful `discovery.load`
  event also carries `source`, naming the rung that produced the winning
  candidate.
- Add the optional `metrics` feature, emitting
  `ortho_config.discovery.attempts`, `ortho_config.discovery.outcomes`, and
  `ortho_config.discovery.candidate_failures` counters through the `metrics`
  facade. The feature is off by default and installs no recorder.
- Add the [v0.9.0 migration guide](docs/v0-9-0-migration-guide.md) covering
  the injectable environment source, discovery telemetry, and the `metrics`
  feature.

<!-- markdownlint-disable-next-line MD024 -->
### Changed

- Clarify that `OrthoError::MissingRequiredValues` is proposed future work, not
  part of the current public error surface, and keep the implementation tracked
  in the phase 7 roadmap.
- Report missing `extends` targets with a clear not-found error that names the
  resolved absolute path and the referencing file (closes #110).
- Clarify `ConfigDiscovery::load_first` semantics: the helper now returns
  `Err` when every candidate fails and any discovery errors were recorded, and
  `Ok(None)` only when no candidates exist without errors. Update error
  handling in consumers accordingly.
- Replace the legacy `serde_yaml` integration with a feature-gated
  `SaphyrYaml` provider backed by `serde-saphyr`, enabling YAML 1.2 semantics
  (strict boolean parsing keeps unquoted `yes` as a string and duplicate
  mapping keys raise errors) and removing the transitive `figment/yaml`
  dependency.
- Migrate the `hello_world` behavioural suite from the bespoke `cucumber-rs`
  runner to `rstest-bdd`, introducing a reusable harness fixture, compile-time
  tag filters, and removing the `cucumber`, `gherkin`, and Tokio
  dev-dependencies.

### Changed (design)

- Rename the agent-context defaulting-table row from `skill_manifest_paths` to
  `skill_manifests` to reflect that entries are structured descriptors rather
  than bare paths.

<!-- markdownlint-disable-next-line MD024 -->
### Fixed

- Skip YAML-specific `hello_world` `rstest-bdd` scenarios unless the `yaml`
  feature is enabled, so feature-disabled test runs no longer invoke YAML
  parsing.
- Add doc comments to generated `OrthoConfig` support structs so crates with
  strict `missing_docs` linting build without broad suppressions (closes #253).

[0.11.0]: https://github.com/leynos/ortho-config/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/leynos/ortho-config/compare/v0.9.1...v0.10.0
[0.9.1]: https://github.com/leynos/ortho-config/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/leynos/ortho-config/compare/v0.8.0...v0.9.0
