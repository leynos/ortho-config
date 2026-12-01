# Fail closed for explicit configuration selectors

Status: COMPLETE (implementation; draft pull request and CI pending)

## Purpose

Make explicit configuration selectors fail closed. After this change, a path
added with `ConfigDiscovery::builder(...).add_required_path(...)`, or selected
by a non-empty `ConfigDiscoveryBuilder::env_var(...)` value, must produce an
error when it is missing, unreadable, malformed, uses a disabled format, or
fails to expand its `extends` chain. A later successful automatic candidate
must not hide that error.

The change closes
[issue 437](https://github.com/leynos/ortho-config/issues/437) and consolidates
the still-applicable part of the earlier report that discovery silently skipped
invalid explicit configs. It preserves the buffered-error policy
[issue 96](https://github.com/leynos/ortho-config/issues/96) established for
automatic discovery.

## Context and orientation

The discovery engine lives in `ortho_config/src/discovery/`:

- `load.rs` walks candidates and implements `load_first`,
  `load_first_partitioned`, and `load_first_with_errors`.
- `candidate_set.rs` holds the deduplicated candidate list and the
  `CandidateAccumulator` that builds it.
- `candidates/mod.rs` generates explicit, selector, platform, home, and project
  candidates in preference order.
- `scoped.rs` walks the same list for scope stacking.
- `builder.rs` exposes `add_required_path` and `env_var`.
- `outcome.rs` and `mod.rs` define the partitioned outcome types.

The derive-generated loader in
`ortho_config_macros/src/derive/load_impl/discovery.rs` already appends
`required_errors` even when layers load, so fixing the selector's requiredness
propagates to derived consumers without a macro change.

## Constraints

- Automatic discovery candidates stay optional, preserving issue 96's buffered
  error policy.
- An unset or empty selector value selects nothing and must not fail closed.
- `load_first_with_errors` and `load_first_partitioned` keep their existing
  bucket behaviour; only `load_first` gains the fatal required-error check.
- Public API changes are limited to documented behaviour; no new public type is
  required.
- The repository's Clippy configuration caps functions at four arguments, so
  candidate metadata must be grouped rather than added as another positional
  parameter.

## Tolerances (exception triggers)

- Stop if the change requires a new public error variant or a change to the
  derive macro.
- Stop if an automatic candidate's failure must become fatal to satisfy a
  consumer; that contradicts the issue 96 contract.
- Stop if a test proves the required-error check must also apply to
  `compose_layer` or `compose_scoped_layers` rather than being the caller's
  policy.

## Risks

- Some existing tests assert the old silent-fallback behaviour. Each affected
  test must be updated deliberately, not deleted.
- Candidate deduplication can let an optional explicit path mask a required
  selector that names the same path; requiredness must be promoted when a later
  rung marks an existing entry required.
- Telemetry expectations change for a failed selector: the candidate event now
  reports `required_failure` instead of `optional_failure`.

## Conformance basis

- Issue 437: fail closed for explicit configuration selectors.
- Issue 96: automatic discovery errors are buffered and optional.
- `docs/design.md`, discovery section: file-layer resolution semantics.
- `docs/users-guide.md`, "Handle every `load_first` outcome".
- ADR-0012 is unaffected: required-error precedence over profile diagnostics is
  preserved.

## Milestones

1. Core discovery: make `load_first` return required errors before any
   fallback, and carry requiredness on each candidate, including selector
   candidates whose value is non-empty.
2. Documentation: update the discovery API doc comments, the users' guide, the
   design document, and `CHANGELOG.md`.
3. Regression coverage: update tests that asserted silent fallback and add
   builder, derive, telemetry, and behavioural scenarios for the fail-closed
   contract.
4. Delivery: run the repository gates, obtain a CodeRabbit review, push, and
   open a draft pull request that closes issue 437.

## Verification plan

- Required-path failure with a valid fallback: `load_first` returns `Err` and
  the error names the required path. Verified by a unit test in
  `ortho_config/src/discovery/tests/loading.rs`.
- Empty required path: `add_required_path("")` is a required failure rather
  than a silent drop, so a fallback cannot satisfy it. Verified by
  `load_first_fails_when_a_required_path_is_empty` in `loading_required.rs`.
- Non-empty selector failure with a valid fallback: the same, for missing,
  malformed, and `extends` failures. Verified by unit and derive tests. The
  public builder's missing-selector case is exercised with a later
  **automatic** platform candidate, not only with an explicit path that
  precedes the selector, by
  `load_first_fails_for_a_missing_selector_before_an_automatic_candidate`.
- Selector unset and empty: automatic discovery still loads. Verified by unit
  tests. This is deliberately distinct from the empty *required path* rule.
- Non-Unicode selected path: the file is read as spelled, never through a
  lossy replacement-character alias. Verified by
  `load_first_reads_a_non_utf8_selected_path_natively` in `loading_required.rs`.
- Deduplication promotion: an optional explicit path later named by the
  selector becomes required. Verified by a unit test in `dedup_tests.rs`.
- Required-after-success traversal: a required path after the first successful
  candidate is still checked, both when the success is a required path and when
  it is an optional explicit path generated before the selector. Verified by
  `loading_required.rs` and the selector tests in `loading.rs`.
- Unanchorable relative selector: a non-empty relative selector whose source
  cannot report a working directory is a required failure, not a fallback.
  Verified by `loading_required.rs` and `injected_env_loaders.rs`.
- Scoped composition: a required selector with no automatic scope is still
  checked by `StackScopes`, so its absence is reported even though its layers
  are not part of the stacked composition. A path shared by two requested
  scopes is reported once, not once per scope. Verified by
  `tests/scoped_required_selector.rs`.
- Deferred formats: a malformed JSON5 or YAML file is a `File` error naming its
  path on **both** discovery routes. In `load_first`, the loader's `extends`
  lookup forces the deferred parse. In `compose_layers` — the route the derive
  uses — chain extraction performs the parse, so it maps the failure to
  `OrthoError::File` rather than `Merge`. Verified by `loading_required.rs`, by
  the JSON5 and YAML cases in `tests/compose_layers.rs`, and by the
  derive-level JSON5 case in `discovery_attributes.rs`.
- Assembly-error telemetry: an empty required path and an unanchorable selector
  are both required failures produced before any candidate exists, and each
  carries the source label of the rung that produced it (`required_explicit`
  versus `selector`) in both the flat and scoped traversals. Verified by
  `explicit_telemetry.rs`.
- Windows selector forms: a drive-relative selector (`C:chosen.toml`) is
  rejected before the source is queried and fails closed with a
  **drive-relative** diagnostic, even when the source could supply a directory.
  A rooted selector (`\chosen.toml`) is anchored through the source directory's
  drive. When the source cannot report a working directory it fails with the
  **unavailable-directory** diagnostic; when it reports a drive-less directory
  such as `\workspace`, the rooted value cannot take a prefix and fails with
  the separate **missing-prefix** diagnostic. Verified by
  `tests/selector_anchoring_windows.rs` on the Windows CI leg. The
  selector-state telemetry case that combines a relative selector with a source
  lacking a directory is separate from the absolute case, whose path is chosen
  per platform because `/etc/x` is not absolute on Windows.
- Windows `extends` values: a drive-relative parent
  (`extends = "C:base.toml"`) is a required `File` error naming the extending
  file on both `load_first` and composition, because `Path::join` would leave
  it drive-relative for Windows to resolve against process state. Verified by
  `tests/extends_windows_paths.rs` with a valid fallback on each route.
- `extends` path resolution: a drive-relative parent
  (`extends = "C:base.toml"`) is rejected with a `File` error naming the child,
  because `Path::join` would leave it drive-relative and Windows would resolve
  it against process state. Verified on both loading routes by
  `tests/extends_windows_paths.rs`.
- Scoped layer identity: two files whose names differ only in bytes that a
  lossy UTF-8 conversion maps to U+FFFD are distinct files, so both contribute
  a layer and project precedence is preserved. Verified by
  `tests/scoped_non_utf8.rs`.
- Derive propagation: `load_from_iter_with_sources` returns
  `OrthoError::File` when the selector names a missing or malformed file even
  when a valid automatic file exists. Verified in
  `ortho_config/tests/discovery_attributes.rs`.
- Behavioural contract: feature scenarios in `config_path.feature` and
  `error_aggregation.feature` exercise the same outcomes through the public
  loader.
- Full gates: `make check-fmt`, `make lint`, `make markdownlint`, and
  `make nixie` pass for the candidate commit. Local `make test` was blocked by
  the `cargo-orthohelp` trybuild child's fixed 900 s deadline under a 100+ deep
  shared compiler queue; the affected suites (33 unit, 252 integration, 148
  example tests) and pytest (128 passed, 5 skipped) passed independently.
- The branch was rebased onto `origin/main` at `de5da700` (which added #440's
  `CsvEnv` deep merge and #435's roff escaping) after the repairs. Only
  `CHANGELOG.md` conflicted; both sides' `Unreleased` sections are preserved.
  `git range-diff` reports every replayed commit patch-identical, and
  `origin/main` is an ancestor of the result.
- Assessment repair gates, head `7613c287`: `make check-fmt` passes;
  `make lint` passes all four phases (cargo doc 3m20s, Clippy 18m31s, Whitaker
  45m05s, interrogate 100% of 1055 items). `make markdownlint` and `make nixie`
  passed on the preceding head with identical documentation bytes. `make test`
  again aborted in `test-warmup`: the six warm-up binaries ran, and only
  `cargo-orthohelp`'s `golden_tests` failed — 35 passed, 6 failed. All seven
  `fixture_agent_context_matches_snapshot` cases logged "running for over 60
  seconds" at the same time, two then passed, and five exceeded the 480 s
  command deadline. That is the known plain-`cargo test` race on the shared
  `target/orthohelp` bridge target, which CI's nextest test-groups serialize;
  it is not an assertion failure in this change. The previously failing
  `must_use_compile_tests` passed (19/19, 563 s), as did the other five warm-up
  binaries. Targeted affected suites on this head: 35 discovery unit tests, 14
  `compose_layers`, 2 `scoped_required_selector`, 8 `scoped_stacking`, 10
  `scoped_layers`, 2 `extends_chain_proptest`, 14 `discovery_attributes`, 8
  `injected_env_loaders`, 4 `error_aggregation`, 7 `load_with_sources`, and 6
  `injected_env_source_properties`. The disabled-format regression passes under
  default features:
  `cargo test -p ortho_config --lib load_first_fails_when_selector_format_is_disabled`.
- Symlink coverage and complexity, head `8139d416`: the symlink regression now
  also composes the link through `ConfigDiscovery::compose_layers`, and
  `file_exists_and_is_regular` is split into canonicalization, parent-open, and
  entry-classification helpers after CodeScene flagged its cyclomatic
  complexity. Local `cs delta` reports 10.00.
- Symlink repair, head `9e108c7d`+merge: the cap-std metadata check is
  confined to the opened directory, so an outward-pointing symlink would be
  rejected. The loader now canonicalizes the selected path first, then checks
  and reads the target through its own parent handle. The native-I/O helpers
  moved to `file/io.rs`, keeping `loader.rs` under the 400-line module cap.
  Regression: `selected_symlinks_outside_their_directory_are_followed`
  (absolute and `..` targets).
- Contract repair, head `b0d95fa8`: CI's Windows build-test showed that main's
  Windows-path suite and the v0.12 migration guide still expected a
  drive-relative *selector* to fall back silently. Issue #437 makes a non-empty
  selector required, so both now state the required failure while keeping
  `dropped` as the telemetry state. `make lint` passes all four phases (cargo
  doc 10m41s, Clippy 10m25s, Whitaker 12m08s, interrogate 100% of 1055 items),
  and a Windows-target Clippy run over that suite passes.
- Merge of `origin/main` at `99144015` (derive-level CLI spelling opt-outs),
  head `77d1ea0b`: the merge is clean and `make lint` passes all four phases
  (cargo doc 3m05s, Clippy 4m02s, Whitaker 4m08s, interrogate 100% of 1055
  items), with format, Markdown and the affected tests green.
- CI repair, head `8c0a6c5d`: CI's Windows build-test failed because the
  Windows-only `extends` regression compared a temporary path in its 8.3 short
  spelling while the loader reports the canonical long form; the expectation is
  canonicalized. `make check-fmt` and `make lint` (cargo doc 4m07s, Clippy
  5m44s, Whitaker 11m04s, interrogate 100% of 1055 items) pass, and a
  Windows-target Clippy run over the test target passes.
- Round-12 repair gates, head `806bda47`: `make check-fmt`, `make lint` (cargo
  doc 1m00s, Clippy 38s, Whitaker 14s, interrogate 100% of 1055 items),
  `make markdownlint` (including spelling), and `make nixie` pass. The
  telemetry suite passes and local `cs delta` reports no issues.
- Round-11 repair gates, head `19bca07b`: `make check-fmt`, `make lint` (all
  four phases green), `make markdownlint` (including spelling), and
  `make nixie` pass; the telemetry suite passes and local `cs delta` reports
  10.00 with no issues after the assembly-failure cases were unified.
- Round-10 repair gates, head `4c050d99`: `make check-fmt`, `make lint` (cargo
  doc 1m02s, Clippy 42s, Whitaker 32s, interrogate 100% of 1055 items), and the
  telemetry suite pass.
- Round-9 repair gates, head `8704bc17`: `make check-fmt`, `make lint` (cargo
  doc 1m08s, Clippy 1m25s, Whitaker 54s, interrogate 100% of 1055 items),
  `make markdownlint` (including spelling), and `make nixie` pass. A
  Windows-target Clippy run over both Windows-only test targets passes, which
  covers the advisory `indexing_slicing` rejection; local `cs delta` reports no
  issues.
- Round-8 repair gates, head `9ebd530e`: `make check-fmt`, `make lint`
  (cargo doc 1m09s, Clippy 56s, Whitaker 32s, interrogate 100% of 1055 items),
  `make markdownlint` (including spelling), and `make nixie` pass. Linux Clippy
  on all targets/features and the Windows-target `cargo check` compile the
  updated regressions; local `cs delta --staged` reports no issues.
- Round-7 repair gates, head `96673dbd`: `make check-fmt`, `make lint`
  (cargo doc 1m58s, Clippy 4m01s, Whitaker 3m58s, interrogate 100% of 1055
  items), `make markdownlint` (including spelling), and `make nixie` pass.
  Linux Clippy on all targets/features and the affected unit tests pass; a
  Windows-target `cargo check --tests --all-features` compiles the Windows-only
  regressions for drive-relative `extends` values and the prefix-less selector
  diagnostic. Local `cs delta --staged` reports no issues.
- Merge of `origin/main` at `1391620c` (which added #777's bounded iterative
  `extends` walk), head `0703100c`: main's walk is kept, and this branch's
  native filesystem access, native chain paths, and `File` mapping for
  deferred-format parse failures are re-applied on top of it. The YAML-only
  `helpers` module is gated again, which the default-feature doc build requires.
  `make check-fmt`, `make lint` (cargo doc 2m28s, Clippy 5m37s, Whitaker
  6m13s, interrogate 100% of 1055 items), `make markdownlint` (including
  spelling), and `make nixie` pass. The affected suites and the Windows-target
  check pass, and local `cs delta origin/main` reports no issues.
- Merge of `origin/main` at `e529b610` (which added #791's Windows path
  policy), head `7c26ee31`: main's `anchor.rs` and restructured
  `discovery_telemetry.rs` were taken as-is; the selector diagnostic
  distinction and the `explicit_telemetry` submodule were retained, and the
  duplicated selector-state cases removed. `make check-fmt`, `make lint` (cargo
  doc 3m29s, Clippy 8m57s, Whitaker 6m40s, interrogate 100% of 1055 items),
  `make markdownlint` (including spelling), and `make nixie` pass. The affected
  suites pass (39 discovery unit tests; 15 `compose_layers`; 15
  `discovery_attributes`; 49 `discovery_telemetry`), and a Windows-target
  `cargo check --tests --all-features` passes. Local `cs delta origin/main`
  reports no issues in the checked changes.
- Round-4 repair gates, head `1833e2e3`: `make check-fmt`, `make lint`
  (cargo doc 4m06s, Clippy 9m50s, Whitaker 6m30s, interrogate 100% of 1055
  items), `make markdownlint` (including spelling), and `make nixie` pass. The
  Windows-target `cargo check --tests --all-features` passes with the new
  diagnostic assertions. Affected suites: 36 discovery unit tests and 46
  `discovery_telemetry` cases, including the platform-split selector-state
  cases and both traversals of the unanchorable-selector failure.
- Round-3 repair gates, head `68ccf721`: `make check-fmt`, `make lint`
  (cargo doc 9m14s, Clippy 7m01s, Whitaker 6m30s, interrogate 100% of 1055
  items), `make markdownlint` (including spelling), and `make nixie` pass. A
  Windows-target `cargo check --tests --all-features` passes, exercising the
  Windows-only anchoring regressions that Linux compiles out. Affected suites
  on this head: 36 discovery unit tests, 15 `compose_layers`, 15
  `discovery_attributes`, 46 `discovery_telemetry` (the unanchorable-selector
  case runs for both traversals), and the scoped and deferred-format suites.
  Local `cs delta --staged` reports 10.00 for both files it previously flagged.
  On the preceding head, CI's advisory Windows beta Clippy passed after the
  import fix; the Linux packaging dry run failed while downloading
  `cargo-binstall` (HTTP 618) in the setup step, which is infrastructure, not
  this change.
- Round-2 repair gates, head `64a916bb`: `make check-fmt`, `make lint`
  (cargo doc, Clippy, Whitaker 12m35s, interrogate 100% of 1055 items),
  `make markdownlint` (including spelling), and `make nixie` pass. Affected
  suites on this head: 36 discovery unit tests; 15 `compose_layers` (JSON5 and
  YAML deferred-format cases); 1 `scoped_non_utf8`; 15 `discovery_attributes`
  (including the derive-level JSON5 case); 44 `discovery_telemetry` (including
  the two assembly-source cases); and the `scoped_layers`, `scoped_stacking`,
  `scoped_required_selector`, `extends_chain_proptest`, `extends`,
  `error_aggregation`, `load_with_sources`, and `injected_env_loaders` suites.
  The advisory Windows beta Clippy failure on the previous head was an unused
  `anyhow::Context` import in a Unix-only test; the import now lives inside
  that test. A local Windows-target proxy Clippy run timed out under host load
  and is not offered as a certificate.
- Coverage addition at `fab8ff0b`: a public-builder `load_first()` case pairs a
  missing selector with a later automatic platform candidate, which is the
  issue's scenario rather than an explicit path generated before the selector.
  `make lint` was re-run for this head and passed all four phases (cargo doc
  2m49s, Clippy 1m38s, Whitaker 1m21s, interrogate 100% of 1055 items). A first
  attempt was terminated externally by SIGTERM during `lint-clippy` (exit 143)
  with zero lint diagnostics; the host was saturated by unrelated repositories'
  builds. The retry on the same frozen head is the certificate.
- Post-rebase gates, head `edbe99e0` (base `de5da700`): `make check-fmt` passes
  (120 files), and `make lint` passes all four phases on the combined tree
  (cargo doc 2m48s, Clippy 12m38s, Whitaker 8m41s, interrogate 100% of 1055
  items). The affected suites were re-run on this base: 35 discovery unit tests
  plus 75 integration tests across `compose_layers`, `scoped_required_selector`,
  `scoped_stacking`, `scoped_layers`, `extends_chain_proptest`,
  `discovery_attributes`, `injected_env_loaders`, `error_aggregation`,
  `load_with_sources`, and `injected_env_source_properties`, all passing.
  `make markdownlint` and `make nixie` passed on the pre-rebase head; the only
  documentation change since is the `CHANGELOG.md` merge and this record, and
  `make check-fmt` re-validated the Markdown wrapping.
- CI run 45002542265 passed every required and advisory job:
  `build-test (linux)` in 36m 5s, `build-test (windows)` in 36m 19s, both
  Clippy legs, the MSRV build, and all packaging dry runs. That supplies the
  complete test signal the local trybuild deadline could not.

## Progress

- [x] Branch renamed and tracking
  `origin/issue-437-fail-closed-for-explicit-configuration-selectors`.
- [x] ExecPlan recorded.
- [x] Core discovery change: per-candidate requiredness, required selector, and
  fail-closed `load_first`.
- [x] Documentation and changelog.
- [x] Regression tests at builder, derive, telemetry, example, and BDD level.
- [x] Repository gates: format, lint, Markdown, spelling, Mermaid, affected
  suites, and pytest are green. The only local red was the untouched
  `cargo-orthohelp` trybuild deadline under host saturation.
- [x] CodeRabbit review: six rounds requested; every finding dispositioned,
  and the rounds after the first were re-reviewed until only documentation and
  test-hygiene items remained, all fixed. The final confirmation attempt hit
  the shared review quota.
- [x] Full test signal: CI run 45002542265 passed `build-test (linux)` and
  `build-test (windows)` plus every advisory job.
- [x] Draft pull request opened:
      [PR 726](https://github.com/leynos/ortho-config/pull/726).
- [x] Post-publication assessments, round 1: three ExecPlan gaps and two
  original-issue gaps repaired, plus a public-builder coverage case.
- [x] Post-publication assessments, round 2: assembly-error source labels,
  native layer identity for non-Unicode scoped files, YAML composition
  coverage, and a derive-level deferred-format regression.
- [x] Post-publication assessments, round 3: Windows drive-relative and
  root-relative selector anchoring, unanchorable-selector telemetry in both
  traversals, and CodeScene duplication removal in the new tests.
- [x] Post-publication assessments, round 4: platform-absolute telemetry case,
  and distinct diagnostics for drive-relative versus source-without-directory
  selector failures.
- [x] Post-publication assessments, round 5: plan wording corrected, and the
  branch merged with `main`'s #791 Windows path policy, keeping only the
  selector diagnostic distinction on top of it.
- [x] Post-publication assessments, round 6: merged `main`'s #777 bounded
  `extends` walk and re-applied the native-path and deferred-format loader
  guarantees on its new structure.
- [x] Post-publication assessments, round 7: drive-relative `extends` values
  fail closed on both routes, and the selector distinguishes a drive-less
  source directory from a missing one.
- [x] Post-publication assessments, round 8: users' and developers' guides
  distinguish a selector's required error from optional path handling, the
  inheritance design records the drive-relative `extends` exception with
  migration guidance, and the Windows `extends` regressions keep a valid
  fallback on each route.
- [x] Post-publication assessments, round 9: users' guide records the Windows
  drive-relative `extends` restriction and its migration, and the Windows
  regressions use checked access so the advisory Clippy leg passes.
- [x] Post-publication assessments, round 10: the scoped empty-path telemetry
  test asserts the `required_failure` outcome as well as the source and
  operation.
- [x] Post-publication assessments, round 11: the flat/scoped empty-path and
  selector telemetry cases became one table, clearing CodeScene duplication.
- [x] Post-publication assessments, round 12: the unanchorable-selector
  telemetry fixture pins `XDG_CONFIG_DIRS`, so host configuration cannot add a
  second failure event.

## Surprises & discoveries

- `ortho_config/tests/load_with_sources.rs` had a test that documented the
  selector as optional and relied on a malformed selector being buffered while
  a later XDG file supplied the profile chain. It now uses a malformed
  automatic candidate for that case and a separate test proves the selector
  error surfaces.
- The BDD support directory is `ortho_config/tests/rstest_bdd_support/`, not
  `ortho_config/tests/rstest_bdd/` as the original task sketch named.
- `examples/hello_world/src/cli/discovery.rs` is a handwritten
  `compose_layer` consumer with the same fall-through bug as `load_first`. It
  now aggregates required errors before returning a layer.
- The four-argument Clippy ceiling and the 400-line file cap both shaped the
  accumulator API: three thin `push_*` methods build a private `CandidateSpec`,
  keeping call sites short without adding a fifth positional argument.
- Review found the first-success walk was still too eager: optional explicit
  paths are generated before the selector, so a valid optional path could end
  the walk before the required selector was checked. The walk now skips only
  optional candidates after a success and still attempts every remaining
  required one.
- Review also found that an unanchorable relative selector was silently
  dropped. It now produces a required assembly error, so `load_first` fails
  rather than falling back to the process working directory.
- Review found a second traversal gap in `StackScopes`: a required selector has
  no automatic scope, so the per-scope walk never attempted it. A pre-pass now
  checks required candidates that no requested scope will visit.
- Review suspected that JSON5 and YAML deferred parse errors could be
  discarded with a later required selector's value. For `load_first` the
  suspicion does not hold: `load_config_file` already queries `extends`, which
  forces the deferred parse into a `File` error before `build` runs, and
  regression tests pin that. A later assessment showed the scope of that
  finding was narrower than first recorded: `load_config_file_as_chain` — used
  by `compose_layers()` and therefore by every derive — extracted the value
  before the `extends` check and reported `Merge`. That route was fixed; see
  the corresponding entry under Surprises & discoveries.
- Whitaker's module-size rule enforces the 400-line cap. The selector handling
  moved into `candidates/selector.rs`, and the unanchored-selector error moved
  with it out of `load.rs`; both parent modules are now under the cap.
- Review found test-hygiene issues: a host `/etc/xdg` file could change the
  required-candidate telemetry outcome, and the unreadable-file fixture used
  `std::fs` beside its `cap_std` directory. The XDG base is now a fixture
  directory, and permissions and the read probe go through the same capability.
- `allow-expect-in-tests` does not cover helper functions, and
  `panic_in_result_fn` forbids assertions in `Result`-returning tests. The
  telemetry helper stays infallible and the test function owns its `expect`.
- The host compiler queue stayed 100–500 requests deep throughout. The
  `cargo-orthohelp` trybuild child has a fixed 900 s deadline and timed out
  even alone with a warm 482 MB fixture cache. This is infrastructure
  saturation, not an assertion failure in this change.
- The post-publication ExecPlan assessment found that an empty
  `add_required_path("")` was dropped regardless of requiredness, so it could
  still fall through to a valid fallback. The accumulator now records it as a
  required assembly error, pinned by
  `load_first_fails_when_a_required_path_is_empty`. The empty *selector* rule
  is unchanged and still selects nothing, which
  `load_first_ignores_unset_or_empty_selector` continues to pin.
- The same assessment found the deferred-format note above was too narrow. It
  holds for `load_first`, whose `extends` lookup forces the parse, but
  `load_config_file_as_chain` extracts the value *before* checking `extends`,
  so a malformed JSON5 or YAML file surfaced as `OrthoError::Merge` there.
  Since the derive composes through `compose_layers()`, every derived consumer
  saw the wrong variant. Chain extraction now maps the failure to
  `OrthoError::File` with the path, pinned by
  `a_malformed_deferred_format_composes_as_a_file_error`.
- The original-issue assessment found that the loader converted a selected path
  to UTF-8 before touching the filesystem, replacing invalid bytes with U+FFFD.
  A selection of `bad\xff.toml` could therefore be answered by a readable
  `bad\u{fffd}.toml`, hiding a missing required file. Existence checks and
  reads now use the native path; lossy conversion remains only for display and
  layer provenance. Pinned by
  `load_first_reads_a_non_utf8_selected_path_natively`. The UTF-8 directory
  helpers are now `yaml`-gated: only that provider still uses them.
- The ExecPlan assessment also found scoped composition could report one
  required failure twice. A path generated by both the user and project scopes
  is attempted by each scope's walk, and a missing one was recorded once per
  scope. Required failures are now de-duplicated across scopes, pinned by
  `stack_scopes_reports_a_shared_required_path_once`. Layer ordering is
  untouched.
- Both assessments observed that CI's coverage configurations enable `json5`,
  so the disabled-format regression only runs under default features. It was
  verified separately:
  `cargo test -p ortho_config --lib load_first_fails_when_selector_format_is_disabled`
  passes.

## Decision log

- Group candidate metadata in a `CandidateSpec` passed to `push_unique`, rather
  than adding a fifth positional argument. The repository's Clippy threshold is
  four arguments including the receiver.
- Expose three thin `push_required`, `push_optional`, and `push_automatic`
  methods so candidate generation reads as policy rather than struct literals.
  This also keeps the generation module inside the 400-line file cap.
- Promote requiredness when deduplication meets an existing entry, so a
  selector naming the same path as an earlier optional explicit path still
  fails closed.
- Keep `compose_layer`, `compose_layers`, and `compose_scoped_layers` returning
  partitioned outcomes; their callers already choose how to surface required
  errors, and the derive does so eagerly. The handwritten example consumer was
  updated to follow that contract.
- Carry an unanchorable selector's error on `CandidateSet` as an assembly
  error rather than inventing a candidate path the loader must not read. Both
  the flat walk and the scoped walk record it in the required bucket with the
  `selector` source label.
- Check remaining required candidates after the first success, but keep the
  first success's value and precedence. Optional candidates after that point
  are still skipped, so the optional-error suppression contract is unchanged.
- In `StackScopes`, check required candidates that no requested scope owns in a
  single pre-pass, and skip candidates a requested scope will visit so their
  errors are not recorded twice. The pre-pass discards any successful layers:
  explicit selection remains outside the stacked composition's value.
- Do not add an extraction pass to `load_first_partitioned`: the loader's
  `extends` lookup already forces deferred JSON5/YAML parse errors, and the new
  regression tests pin the resulting `File` error.
- Split selector resolution into `candidates/selector.rs` rather than relaxing
  Whitaker's module-size rule. The rule is a single, enforceable cap; moving
  cohesive selector code is the honest fix.
- Keep test helpers infallible where their only fallible step is fixture
  creation the test itself can own. This accommodates both
  `allow-expect-in-tests` and `panic_in_result_fn` without suppression.

## Outcomes & retrospective

The fail-closed contract is implemented and covered at every level the issue
named. `ConfigDiscovery::load_first` now returns required diagnostics before
any fallback, a non-empty `env_var` value is a required candidate, and
deduplication promotes requiredness rather than letting an earlier optional
entry relax it. Automatic discovery candidates remain optional, so the issue 96
buffered-error policy still holds for them.

The derive already had the correct policy, so the selector fix propagated with
no macro change; but the `hello_world` example carried its own copy of the old
fall-through logic, which shows the hazard of handwritten consumers of
partitioned outcomes. The repository's four-argument Clippy ceiling and
400-line module cap also shaped the implementation: candidate metadata is
grouped in a private `CandidateSpec`, and selector resolution now lives in
`candidates/selector.rs` rather than stretching its parent module.

Review found four genuine gaps beyond the original report: the walk could stop
before a later required selector, an unanchorable relative selector was dropped,
`StackScopes` never attempted scope-less required selectors, and test fixtures
could see a host `/etc/xdg` file. All four are fixed and pinned by regression
tests. A suspected JSON5/YAML deferred-parse gap was **not** disproved in
general: the `load_first` route does force the parse through its `extends`
lookup, but chain composition for `compose_layers()` extracted the value first
and reported `Merge`. That second route is fixed, with JSON5 and YAML cases in
`compose_layers.rs` and a derive-level JSON5 regression.

Verification evidence: `make check-fmt`, `make lint`, `make markdownlint`, and
`make nixie` pass; 33 discovery unit tests, 252 affected integration tests
(including 103 behavioural scenarios), 148 example tests, and 128 Python tests
pass. The full `make test` is locally blocked by the untouched
`cargo-orthohelp` trybuild child's 900 s deadline under host compiler-queue
saturation; CI provides that signal. Each regression test was written to fail
against the pre-change behaviour.
