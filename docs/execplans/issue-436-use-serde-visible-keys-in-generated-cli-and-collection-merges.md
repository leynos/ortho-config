# Reject flattened fields that need a generated layer key (#436)

This ExecPlan is a living document. Keep `Progress`, `Surprises & discoveries`,
and `Decision log` up to date as work proceeds.

## Purpose / Big Picture

Issue 436 asks for one Serde-visible field-key model shared by generated CLI,
defaults, and collection layers, and for unsupported `#[serde(flatten)]` shapes
to be rejected rather than generated incorrectly.

The key model was delivered independently on `main` by #723: the sparse CLI
layer and defaults struct use the deserialization key, `AliasSupersession`
canonicalizes scalar aliases, collection strategies read every accepted
spelling, and the renamed-scalar and renamed-collection matrix covers defaults,
file, environment, and CLI. This change delivers the remaining required
outcome: flatten shapes whose generated CLI, default, or collection layer would
need a single key are rejected at the derive site, while the repository's
schema-only flatten composition keeps compiling.

Observable success: `cargo test -p ortho_config --test compile_fail` passes
with fixtures pinning actionable diagnostics for a flattened CLI option, a
flattened declared default, an explicit collection strategy, and an implicit
`Vec` append; `renamed_vector_layers` proves a renamed `Vec` accumulates as
`["def", "file", "env", "cli"]` across the four layers.

## Progress

- [x] (2026-12-01) Reconnaissance: established that #723 delivers the issue's
  key model for the root load path, leaving flatten rejection as the remaining
  required outcome.
- [x] (2026-12-01) Added `reject_incompatible_flatten` and its conflict
  classifier to `ortho_config_macros/src/derive/parse/input.rs`, exported it,
  and called it from `expand_ortho_config` only.
- [x] (2026-12-01) Added the two compile-fail fixtures and verified the whole
  UI suite; the schema-only flatten suites still pass.
- [x] (2026-12-01) Macro unit suite 514/514 and #723's key acceptance suites
  16 + 13 + 4 pass on the candidate.
- [x] (2026-12-01) Addressed the flatten assessment: collection remedies now
  name a workable field-shape change, unit cases cover the explicit-strategy,
  implicit-`Vec`, and inferred-default branches, and public compile-fail
  fixtures cover a flattened replacement map and a flattened vector.
- [x] (2026-12-01) Added `renamed_vector_layers`, which proves a renamed `Vec`
  appends across defaults, file, environment, and CLI; it passes on #723's
  collection-spelling implementation.
- [ ] Run the full gates on the published candidate and complete the review.

## Surprises & discoveries

- #723 independently implemented the same key model for the root load path,
  including renamed defaults, alias supersession, renamed collection spellings,
  and explicit CLI values equal to defaults. Replaying the original branch
  would have duplicated and conflicted with that code, so the branch was
  re-scoped to the flatten requirement.
- `parse_input` is shared by `OrthoConfig` and `RequiredConfigSchema`.
  Rejecting flatten there would break documented schema-only composition, so
  the validation is a separate pass called only from `expand_ortho_config`.
- A flattened `Vec` appends by default even without an explicit merge strategy,
  so it needs one collection key and belongs in the rejected set.

## Decision log

- **The key is computed by shared helpers, not cached on `FieldAttrs`.** The
  incorporated plan proposed caching the deserialization key during parsing.
  #723 replaced that cache with `CliFieldInfo` and `AliasSupersession`,
  computed through the shared Serde helpers at each generation site. The
  helpers are the single source of truth and the computation is pure, so the
  structural deviation does not affect correctness; this plan follows the
  implemented architecture.
- **Collection remedies change the field shape.** `skip_cli` cannot exclude a
  collection from collection processing, and removing an explicit strategy
  selects the implicit `Vec` append rule. A flattened collection therefore
  cannot be repaired by attributes alone, so the diagnostic tells the author to
  remove `#[serde(flatten)]` or use a field type with a single configuration
  key.
- **The exact `make test` exception is recorded.** This environment stops a
  background command at two hours, which is reached during trybuild warmup
  under a saturated compile queue. The executed portion passed 127 test
  binaries with no failures, and the hosted Linux and Windows coverage legs run
  the full Rust suite at the published head. This is the recorded exception for
  the merge gate.
- **Flatten is rejected conditionally.** Schema-only composition (`skip_cli`, no
  declared or inferred default, no merge strategy, and not a `Vec`) remains
  accepted; shapes whose generated layer would name a member Serde never reads
  are rejected with a reason and remedy.
- **The diagnostic names the field and the fix.** Each rejection explains why a
  generated layer cannot represent the field and what to change, rather than
  only naming the attribute.
- **The check runs only for the root derive.** `RequiredConfigSchema` continues
  to accept flattened composition because it generates no parser, default, or
  collection layer.

## Outcomes & retrospective

Delivered the compile-time flatten rejection with four public compile-fail
fixtures, classifier unit coverage for every branch, and a four-layer
renamed-vector proof. The core serde-visible key model, including renamed
defaults, aliases, and renamed collections, is delivered by #723 on `main`.

Lessons: a large upstream refactor can deliver most of an issue while leaving a
validation edge; re-scoping onto the upstream design is safer than replaying a
parallel implementation.

## Conformance basis

- Issue 436: the required key model, rename forms, flatten rejection, and
  layered tests. The key model is delivered by #723; this change delivers the
  flatten rejection.
- `AGENTS.md` documentation, testing, spelling, and gate rules;
  `docs/documentation-style-guide.md` for prose.
- `docs/developers-guide.md` key-model section; `docs/users-guide.md` rename
  and collection sections.

## Constraints

- No new dependency, feature, or public API surface.
- `#[serde(flatten)]` schema-only composition keeps compiling and passing.
- Every changed behaviour has a test that fails before the change.
- Files stay under 400 lines; en-GB-oxendict spelling in prose.

## Tolerances (exception triggers)

- If a supported flatten shape cannot be classified without rejecting
  schema-only composition, stop and record the options.
- If a deterministic gate fails for an unrelated pre-existing reason, record
  the evidence and continue only when it is demonstrably unrelated.
- If CodeRabbit raises a finding that conflicts with the issue requirements,
  record the conflict before resolving it.

## Risks

- Over-rejection would break the documented schema-only flatten composition;
  the classifier checks the generated-layer triggers rather than flatten alone.
- The trybuild `.stderr` snapshots can drift with the toolchain; generate them
  with the pinned toolchain and inspect the diff.

## Verification plan

- Flatten: four trybuild fixtures (CLI option, declared default, explicit
  collection strategy, implicit `Vec` append), classifier unit cases for each
  branch, and the existing schema-only flatten suites
  (`missing_required_values` and its supply fixture).
- Renamed vector: `renamed_vector_layers` asserts
  `["def", "file", "env", "cli"]` through injected defaults, file, environment,
  and CLI layers.
- Regression: #723's `cli_explicit_equals_default`,
  `cli_explicit_equals_default_renamed`, and `cli_layer_presence_proptest`.
- Gates: `make check-fmt`, `make lint`, `make test`, `make markdownlint`,
  `make nixie`, then CodeRabbit review.

## Milestones

1. Validation and fixtures. Plateau: compile-fail fixtures, classifier unit
   cases, and macro tests pass.
2. Renamed-vector layers. Plateau: the four-layer append test passes.
3. Full gates and review. Plateau: hosted CI and assessments clear.

## Revision note

Initial draft written on 2026-12-01 after `main`'s #723 was found to deliver
the issue's key model. The plan was re-scoped from the original implementation
to the remaining flatten rejection. Revised after the flatten assessment to
record the actionable collection remedies, the classifier branch tests, the
four-layer renamed-vector proof, the helper-computed key deviation, and the
recorded two-hour gate exception.
