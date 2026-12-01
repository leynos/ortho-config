# Lock the `CsvEnv` telemetry contract (#484)

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: COMPLETE

Branch: `issue-484-investigate-csvenv-data-telemetry-concern`

Roadmap item: none. This work follows the review of pull request
[#420](https://github.com/leynos/ortho-config/pull/420), which recorded the
`CsvEnv::data` telemetry concern as out of that pull request's scope.

## Purpose / big picture

`CsvEnv::data` emits a `merge.layer` tracing event when the layer is requested
and one terminal event when collection returns, and it increments the optional
`metrics` counters. Both use a closed vocabulary.

The original defect, recorded in issue
[#484](https://github.com/leynos/ortho-config/issues/484), was that the failure
category came from provider *state* — `matches!(key_transform, Opaque)` —
rather than from the error that occurred. While this branch was under review,
main landed [#789](https://github.com/leynos/ortho-config/pull/789), which
independently introduced a cause-carrying `CsvEnvFailure` enum and
`CollectError`, so the production concern is resolved on `main`.

This plan therefore delivers the part that remains valuable and is not yet on
`main`: the contract is documented in one place and locked by tests that assert
the whole lifecycle, the failure-cause mapping, error preservation, and
telemetry privacy. After this change a maintainer can read the guide, or the
`Provider::data` Rustdoc, and know exactly what a `csv_env` event means and
what it must never contain.

## Constraints

- Do not change the public API, the event name, the field names, the closed
  category set, or the counter names.
- Do not change the returned `figment::Error`; its message, including any key,
  is part of the caller-facing contract.
- Do not modify localization files.
- Every new assertion carries a diagnostic; every module keeps its `//!`
  comment; no source file exceeds 400 lines.
- Gates run sequentially: `make check-fmt`, `make markdownlint`, `make lint`,
  `make test`, and the workspace doctests.

## Tolerances (exception triggers)

- Scope: stop and escalate if the work needs a production behaviour change
  beyond extracting the private nesting seam.
- Size: stop and escalate if an edited source file would exceed 400 lines.
- Evidence: stop and escalate if a test cannot be made deterministic without
  mutating the process environment in-process.
- Iteration: stop and escalate if a deterministic gate fails twice for the
  same reason after a considered repair.

## Risks

- The process-backed `CsvEnv::raw()` cases read the whole process environment,
  so they must run in a child with a cleared environment.
- The bridge-backed `cargo-orthohelp` targets start nested cargo builds with
  fixed deadlines. Under heavy host load they can exceed those deadlines; the
  hosted CI, which serializes them, is the authoritative signal.
- `merge_telemetry.rs` and its integration suites are close to the line
  ceiling, so new coverage goes in `#[path]` submodules.

## Progress

- [x] (2026-11-30) Confirmed the production defect was fixed on `main` by #789,
      which carries `CsvEnvFailure` from each failure origin.
- [x] (2026-11-30) Rebuilt the branch on `main` with only the additive value:
      the private nesting seam, contract tests, and documentation.
- [x] (2026-11-30) Added the lifecycle helper, the counting scan source, the
      process-backed probes, the whole-series metrics case, whole-message error
      assertions, and the returned-error privacy check.
- [x] (2026-11-30) Documented the lifecycle, the conservative opaque rejection,
      the defensive nesting branch, privacy, and the panic limitation; added
      `missing_required_values` to the closed category list.
- [x] (2026-12-01) Added the process-backed collision probe: a provider holding
      an opaque transform whose collection fails on a scalar/object collision.
      A state-based classifier labels it `opaque_key_transform`; the
      cause-based classifier reports `invalid_nesting`. Mutating the collision
      mapping to `OpaqueKeyTransform` makes the probe fail, so it is the
      discriminating witness for the original defect.
- [x] (2026-12-01) Guarded both process probes behind an opt-in marker and
      tested the unmarked path, so a direct run of an ignored test cannot read
      ambient variables.
- [x] (2026-12-01) Compared the complete counter set from the isolated recorder,
      and asserted the collision message and structured path at the provider
      boundary.
- [x] (2026-12-01) Added the cause-to-category unit table for
      `CsvEnvFailure`, moved to `ortho_config/src/merge_telemetry/tests.rs` so
      `merge_telemetry.rs` stays within the 400-line ceiling.
- [x] (2026-12-01) Hardened the assertions again: the lifecycle helper checks
      the complete captured event set and has a negative control; the collision
      and parser probes assert their returned error text never becomes a field;
      the metrics comparison keeps duplicate label names; and both probes have
      an unmarked-path check.
- [x] (2026-12-01) Made the lifecycle negative control discriminating: a valid
      lifecycle plus a `merge.layer` event labelled for another operation is
      accepted by the old operation filter and rejected by the whole-capture
      check. Reverting the helper to the filter makes the case fail.
- [x] (2026-12-01) Ran the full gate set: `make check-fmt`, `make markdownlint`,
      `make lint`, the workspace test suite (non-bridge package, bridge package
      serialized as CI's nextest group does, pytest), and the workspace
      doctests. Hosted review follows publication.

Milestones: EP-M1 is the `nest_entry` seam; EP-M2 is the telemetry contract
documentation; EP-M3 is the regression coverage (lifecycle, ordering, privacy,
metrics, error preservation, and the process-backed witness); EP-M4 is the gate
set and hosted review above.

## Surprises & discoveries

- Observation: main's #789 implemented the same fix while this branch was in
  review. Evidence: `CsvEnvFailure` and `CollectError` on `main`. Impact: the
  production diff was dropped and the branch converged on main's design, so the
  closed vocabulary keeps its single owner.
- Observation: `merge_dicts` became fallible in #780, adding a scalar/object
  collision origin. #789 already maps it to `invalid_nesting`, so no category
  change is needed.
- Observation: plain `cargo test` runs the bridge binaries in parallel, while
  CI's nextest `orthohelp_cache` group serializes them. Under a loaded host the
  parallel form can exceed the fixed nested-build deadlines, so local
  `make test` is load-sensitive for those targets only.

## Decision log

- Decision: converge on `main`'s `CsvEnvFailure`/`CollectError` rather than
  keep this branch's duplicate `FailureCause` type. Rationale: one closed
  vocabulary must have one owner, and main's enum already includes the
  `value_parser` cause. Date: 2026-11-30.
- Decision: keep the `nest_entry` helper even though main's inline guard was
  correct. Rationale: it gives the defensive branch a direct unit-test seam,
  which the issue's acceptance criteria ask for. Date: 2026-11-30.
- Decision: place the new integration coverage in
  `tests/merge_telemetry/contract.rs`. Rationale: the parent suite is already
  near the line ceiling; the submodule keeps one test binary and avoids the
  per-target `dead_code` trap of a second test target. Date: 2026-11-30.
- Decision: record an approved file-size exception for
  `ortho_config/tests/merge_telemetry.rs` (449 lines) and
  `ortho_config/tests/csv_env_parity.rs` (410 lines). Both already exceeded the
  repository's 400-line limit at the comparison base; this change adds a
  handful of lines to wire the new submodule and the whole-message assertion.
  Splitting main's suites is separate work and would enlarge this review, so
  the exception is recorded here and in the PR. Date: 2026-12-01.
- Decision: record local `make test` as load-sensitive for the bridge targets,
  with hosted CI authoritative. Rationale: the failures observed were deadline
  expiries in nested builds, never assertion failures, and the same targets
  pass warm and in CI. Date: 2026-11-30.

## Outcomes & retrospective

Delivered: the `CsvEnv` telemetry contract is documented in the developers
guide and in the `Provider::data` Rustdoc, and locked by tests that cover the
attempt-then-terminal lifecycle, the rejection-before-scan ordering, the
process-backed opaque success path, the complete metrics series set, whole
error-message preservation with metadata checks, and the rule that the returned
error never becomes an event field.

The production defect is fixed on `main` by #789; this change adds no
production behaviour beyond extracting the private nesting seam.

Lesson: a fast-moving `main` can absorb the production half of an in-flight
fix. Converging on the landed design, and keeping the tests and documentation
that the landed change did not include, preserves the value without maintaining
two closed vocabularies.

## Verification plan

- Invariant EP-INV-1: each normal return from `CsvEnv::data` emits exactly one
  attempt event and one terminal event. Verified by `assert_csv_env_lifecycle`
  over injected success, injected opaque rejection, and a process-backed
  success. Non-vacuity: the helper fails on a missing attempt, a duplicate
  terminal event, or an unexpected field.
- Invariant EP-INV-2: the returned error is unchanged. Verified by whole-message
  equality plus `count()` and `missing()` metadata checks; a mutation that
  drops the key from the nesting message fails the unit test.
- Invariant EP-INV-3: no event field carries the returned error text. Verified
  by scanning every captured field for the exact returned message.
- Lemma EP-LEM-1: the cause enum maps one-to-one onto the closed categories.
  Verified by the `rstest` table in `merge_telemetry/tests.rs`, the
  distinct-values check, the integration cases that exercise each category
  separately, and the complete-series metrics case.
- Invariant EP-INV-4 (the original defect): the category reflects the failure
  cause, not the provider state. Verified by the process-backed collision
  probe: the provider holds an opaque transform, so a state-based classifier
  would report `opaque_key_transform`, while the collision is
  `invalid_nesting`. Non-vacuity: mutating the collision mapping to
  `OpaqueKeyTransform` makes the probe fail.
- Axiom: `tracing::debug!` reaches a thread-local subscriber, established by the
  existing capture harness; axiom: Figment drops empty key components before
  nesting, established by the pinned source and exercised through the seam.

## Revision note

Rewritten after converging on `main`: the production fix landed in #789, so the
plan now scopes this branch to the contract tests and documentation.
