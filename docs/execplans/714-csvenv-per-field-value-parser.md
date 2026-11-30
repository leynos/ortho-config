# CsvEnv per-field value parser hook (issue #714)

This ExecPlan is a living document. The sections Progress, Surprises &
Discoveries, Decision Log, and Outcomes & Retrospective must be kept up to date
as work proceeds.

## Purpose / big picture

`CsvEnv` applies one scalar rule to every environment value: `parse_scalar`
recognizes `true`/`false` (ASCII case-insensitive), then falls back to
Figment's text parser. A consumer whose documented configuration accepts
`MY_APP_FLAG=1` therefore cannot use `CsvEnv` for that layer, and Netsuke
maintains a bespoke `figment::Provider` duplicating prefix normalization, `__`
nesting, and injected-snapshot handling solely to add a per-path Boolean rule.

The outcome is `CsvEnv::value_parser(path, parser)`: a chainable builder that
registers a per-path parser. Unregistered paths keep `parse_scalar` exactly as
before, so `JOBS=1` stays an integer while `FLAG=1` becomes a Boolean.

## Constraints and scope

In scope:

- A `CsvEnv` builder option registering parsers keyed by the normalized
  configuration path.
- Raw, untrimmed value delivery to a registered parser.
- Dispatch through both the process-backed and injected `ScanEnvSource` paths.
- Parser errors reported against the offending key path.
- A dedicated bounded telemetry category.
- Acceptance tests through `Figment::extract`, a process/injected parity case,
  and a runnable user-guide example.

Out of scope (deliberate exclusions):

- No derive attribute (`#[ortho_config(value_parser = ...)]`) and no
  generated-loader integration.
- No change to the injected subcommand provider.
- No new non-UTF-8 rejection; the ticket does not require it.
- No new BDD feature: the API has no derived-loader path.

## Progress

- [x] Milestone 1: registry module, builder, dispatch, error-path prefixing,
      telemetry category.
- [x] Milestone 2: behavioural tests, parity case, telemetry redaction test.
- [x] Milestone 3: users-guide example registered for exact-stdout testing,
      design and developer-guide notes.
- [ ] Milestone 4: full gate set, CodeRabbit rounds, PR to merge.
  - [x] All local gates green on `186814fe`.
  - [x] Local `coderabbit review --agent --base main`: 0 findings, twice.
  - [x] Original-issue assessment: verdict `clear` on `186814fe`.
  - [ ] Hosted CI: Linux build-test, CodeScene, and Gecko green; both Clippy
        legs, three packaging dry runs, Windows build-test and MSRV still
        queued on GitHub-hosted capacity.
  - [ ] Mark ready and merge once every check reports.

## Surprises & Discoveries

- `tests/*.rs` files at the `tests/` root are separate integration-test
  crates, so a `#[path]` submodule must live in a *subdirectory*
  (`tests/csv_env_parity/value_parser.rs`), matching the existing `extends.rs` +
  `extends/` layout. A sibling `.rs` file becomes its own crate and cannot see
  the parent's items.
- `rustdoc::private_intra_doc_links` denies a public doc comment that links to
  the private `parse_scalar`; the builder's docs describe the default rule in
  prose instead.
- Whitaker's `module-max-lines` counts the module root, so the parsing helpers
  had to move from `csv_env/mod.rs` into `csv_env/parse.rs`, and the public
  builder into `csv_env/value_parser.rs`.
- CodeRabbit's assessment found that trimming components during registry
  lookup let an emitted `database. enabled` invoke a parser registered for
  `database.enabled`. Figment trims the whole key but preserves whitespace
  inside a component, so registration trims and lookup must not. The regression
  test is non-vacuous: reinstating the trim makes it fail.
- CodeScene's String Heavy Function Arguments rule is a module percentage. It
  flagged `parse.rs` at 53.8% against a 39% threshold; two newtypes (`RawValue`,
  `ConfigKey`) restored 10.00 without splitting functions.

## Decision Log

- **Builder option, not derive attribute.** The issue offers either shape; the
  builder needs no macro change, no new compile-fail surface, and is reachable
  from an injected `MapEnv` in tests. Recorded in `docs/design.md` §4.9.
- **Case-insensitive registry keyed by `Uncased`.** Matches the provider's own
  key comparison, so `lowercase(false)` cannot silently defeat a registration.
- **Empty dot components are inert, not an error.** The builder stays
  infallible, and no collected key can contain an empty component.
- **Parser failure prepends the key path.** Figment resolves provider errors
  against the extraction root, so without this the error names only the leaf
  the parser chose.
- **Fail-fast on the first parser error.** Matches the existing collection
  loop's behaviour for invalid nesting; a provider error is terminal.

## Outcomes & Retrospective

(To be completed after the gates and review.)
