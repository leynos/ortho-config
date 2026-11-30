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
  - [x] Marked ready; CodeRabbit approved `329345bb`, then its Developer
        Documentation pre-merge check required a guide subsection, which the
        documentation commit added.
  - [x] Rebased onto main's #780 after it rewrote `merge_dicts`; the collector
        now classifies a collision as invalid nesting, with telemetry cover.
  - [ ] Hosted CI on the rebased head, then merge.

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
- Main's #780 made `merge_dicts` fallible, so the collector now maps a
  scalar/object collision to `CsvEnvFailure::InvalidNesting` instead of
  treating merging as infallible. Rebasing onto that change required keeping
  both sides' additions to the three shared documents, not choosing one.
- `Publish dry run` is gated on `workflow_dispatch` only, and it verifies
  `ortho_config` against the **published** `ortho_config_macros`, which
  predates the `RequiredConfigSchema` derive. It therefore cannot pass between
  macro releases. Dispatching CI by hand turns that latent step into a red
  required check; the normal `pull_request` run skips it. Prefer a
  `pull_request` run when a head needs a fresh required check.

## Decision Log

- **Builder option, not derive attribute.** The issue offers either shape; the
  builder needs no macro change, no new compile-fail surface, and is reachable
  from an injected `MapEnv` in tests. Recorded in `docs/design.md` §4.9.
- **Case-insensitive registry keyed by `Uncased`.** Matches the provider's own
  key comparison, so `lowercase(false)` cannot silently defeat a registration.
- **Exact emitted-key lookup.** Registration trims padding around each dot
  component, but lookup does not trim the emitted key. Figment trims the whole
  key while preserving whitespace inside a component, so an emitted
  `database. enabled` is a distinct path and must not inherit the parser
  registered for `database.enabled`. The regression test is non-vacuous:
  reinstating the trim makes it fail.
- **Empty dot components are inert, not an error.** The builder stays
  infallible, and no collected key can contain an empty component.
- **Parser failure prepends the key path.** Figment resolves provider errors
  against the extraction root, so without this the error names only the leaf
  the parser chose.
- **Fail-fast on the first parser error.** Matches the existing collection
  loop's behaviour for invalid nesting; a provider error is terminal.

## Outcomes & Retrospective

Delivered `CsvEnv::value_parser(path, parser)` with the four behaviours the
issue requires: unregistered paths keep `parse_scalar`, a registered parser
receives the raw untrimmed value, both environment sources share the dispatch,
and parser failures name the offending key. The acceptance criteria are proven
through `Figment::extract`, a process/injected parity case, a telemetry
redaction case, and an exact-stdout user-guide example.

Two review rounds changed the implementation rather than only its wording. The
original-issue assessment found that trimming components during lookup let an
emitted `database. enabled` invoke a parser registered for `database.enabled`;
the fix separates registration normalization from lookup and carries a
regression test that fails when the trim returns. CodeScene then flagged the
new parsing module for its share of string arguments, which two newtypes
resolved without splitting functions.

What worked: giving the raw value and the emitted key their own types, which
made both the metric and the raw-versus-trimmed contract explicit. What to
carry forward: a `#[path]` test submodule must live in a subdirectory of
`tests/`, and a repository gate that measures a module percentage is answered
by modelling the domain, not by relocating code.
