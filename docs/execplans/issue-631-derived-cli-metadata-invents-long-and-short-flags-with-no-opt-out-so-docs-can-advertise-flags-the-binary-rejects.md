# Add CLI spelling opt-outs to `#[derive(OrthoConfig)]` (#631)

This ExecPlan is a living document. Keep `Progress`, `Surprises & discoveries`,
and `Decision log` up to date as work proceeds.

Status: APPROVED — the issue carries an agreed coding plan, and the
implementation assignment authorizes delivery.

## Purpose / Big Picture

`resolve_cli_field` derives a long flag for every field that is not `skip_cli`,
and `resolve_short_flag` derives a short flag whenever `cli_short` is unset.
There is no spelling for "document the long flag but derive no short", and no
spelling for "this configuration field is not a flag at all" short of
`skip_cli`, which drops the field from the CLI metadata entirely.

Both behaviours are correct for the derive's own generated clap parser, which
does accept every derived flag. They are wrong for the documentation-only
consumers `cargo-orthohelp` serves: a real CLI's parser is usually handwritten,
and the generated metadata is then the only description of it. When the derived
surface and the real parser disagree, the generated man page advertises flags
the binary rejects.

After this change an author can write:

```rust
#[derive(Deserialize, Serialize, OrthoConfig)]
struct Config {
    /// Default build targets used when none are specified on the CLI.
    #[ortho_config(cli_long = "default-target", cli_short = false)]
    default_targets: Vec<String>,
}
```

The generated parser accepts `--default-target`, rejects `-d`, and the
documentation IR reports `long: Some("default-target")` with `short: None`.
Disabling both spellings is equivalent to `skip_cli`: the field keeps its file
and environment metadata, gains no clap argument, and is accepted by the
generated parser only through those other layers.

Observable success:

1. A field declared `cli_short = false` accepts its long flag and rejects the
   short flag the derive used to invent.
2. A field declared `cli_long = false` accepts its short flag and rejects the
   long flag the derive used to invent.
3. A field with both spellings disabled loads from a file and the environment,
   and the generated parser rejects both flag spellings.
4. An unknown nested `cli(...)` key such as `cli(no_short)` is a compile error
   naming the accepted keys.

## Constraints

- Existing derivation must be unchanged when no field uses `false`. Golden
  files, snapshots, and wire contracts for existing fixtures must not change.
- The documentation IR schema, `cargo-orthohelp/src/schema/field.rs`, the
  renderers, policy bypass matching, and agent-context projection are already
  optional and must not change.
- `skip_cli` fields keep `cli: None` in the IR. Environment and file metadata
  are retained for them, before and after this change.
- The top-level unknown-key discard in `parse/field_attrs.rs` stays; only the
  closed four-key nested `cli(...)` namespace becomes strict.
- The pre-existing `skip_cli` on a `config_path` field hazard is out of scope.
- Files stay under 400 lines.
- en-GB-oxendict spelling in comments and documentation.

## Tolerances (exception triggers)

- More than 3 escalations to the plan's stated file layout.
- Any existing golden, snapshot, or wire-contract fixture needing an update.
- Any change required in `cargo-orthohelp` outside test fixtures.
- More than 1,200 net lines of code across the change, excluding this plan.

## Risks

- A both-disabled field normalizes into the `skip_cli` path; if normalization
  runs after CLI resolution, the builder would emit a clap argument with no
  long and no short. Normalization is therefore done while parsing, before any
  consumer observes `FieldAttrs`.
- A `config_path` field with both spellings disabled would produce generated
  member access on a field the CLI struct does not carry. The derive rejects it
  with an explanatory diagnostic.
- A `cli_default_as_absent` field that is skipped would make generated code ask
  clap's `value_source` about an argument that does not exist. The defaults
  builder now excludes skipped fields.

## Progress

- [x] (2026-11-30) Branch renamed, Lody session titled, issue comment posted.
- [x] (2026-11-30) Reconnaissance of parse, build, docs IR, tests, and docs.
- [x] (2026-11-30) ExecPlan drafted.
- [x] (2026-11-30) Task 1: parsing contract and both-disabled normalization.
- [x] (2026-11-30) Task 2: optional spellings through the builder and docs
      metadata.
- [x] (2026-11-30) Task 3: tests, trybuild fixtures, and documentation.
- [x] (2026-11-30) `make check-fmt`, `make lint` green. Four clippy rounds
      produced the `Spelling` enum, a test-only accessor, and two
      `needless_raw_string_hashes`/`useless_conversion` fixes.
- [x] (2026-11-30) `make test-warmup` green; `boundary-prepare` green after
      3,122 s under compile-admission contention; the `boundary` suite green
      (72 passed); Python suite green (128 passed, 5 skipped).
- [x] (2026-11-30) Workspace suite green except two tests that timed out
      inside a nested Cargo build under the host's admission queue. Both pass
      in isolation (the artefact-lease test at 119 s against a 120 s
      allowance), which is the load signature, not a code failure.
- [x] (2026-11-30) `documented_rust_compiles_and_runs` green with the new
      compiled guide example and its runtime contract.
- [x] (2026-12-01) Draft PR #790 opened; hosted CI green on `350bedf4`
      (build-test linux and windows, Clippy, MSRV, all packaging legs,
      CodeScene, Gecko).
- [x] (2026-12-01) Cleared a CodeRabbit finding: the `config_path` rejection
      moved to the `OrthoConfig` root expansion so the shared parser no longer
      refuses a schema-only nested type. A pass fixture pins the case.
- [x] (2026-12-01) Cleared three CodeScene advisory findings by sharing the
      spelling parser and tabulating both opt-out test suites.
- [ ] Original-issue completeness and correctness assessment (requested
      2026-12-01, `ORTHO-631-ISSUE-ASSESS-20261201`).
- [ ] Readiness transition present in the PR state, merged once equilibrium
      holds.

## Surprises & discoveries

- (2026-11-30) `cargo-orthohelp`'s renderers already implement all four
  long/short combinations in `format_flag` and `format_flag_suffix`, so no
  renderer change is needed.
- (2026-11-30) `components.rs` hard-codes `has_config_path = true`, which is
  why a skipped `config_path` generates invalid member access. The plan scopes
  the new diagnostic to the new spelling only.

## Decision log

- (2026-11-30) Carry the opt-out as `Option<Option<T>>` rather than adding a
  second boolean key. This keeps a single last-write-wins slot across repeated
  keys and mixed flat/nested forms, matching the existing parser behaviour.
- (2026-11-30) Normalize "both spellings disabled" into `CliFieldMode::Skipped`
  while parsing, keeping the disabled values on `FieldAttrs` so the builder can
  assert the invariant that it never sees both.
- (2026-11-30) `CliFieldMetadata.long` and `.short` become optional so the
  metadata producer and the parser emitter cannot disagree.
- (2026-11-30) Required-value route hints prefer `--long`, and fall back to
  `-short` only when no long exists. Existing outputs are unchanged because
  every existing field has a long.

## Verification plan

Obligations and their discharge:

- A disabled spelling is never validated, reserved, or allocated. Discharged by
  unit tests in `ortho_config_macros/src/derive/build/cli/tests.rs` showing a
  later field reusing the withheld letter and long name.
- A both-disabled field never reaches the clap emitter. Discharged by a parse
  unit test asserting `CliFieldMode::Skipped` and by the internal invariant
  error in `resolve_cli_field`.
- The generated parser and the IR describe the same flags. Discharged by
  `clap_integration` runtime tests that accept the documented spelling and
  reject the withheld one, plus `docs_ir_fields` assertions.
- Unknown nested `cli(...)` keys fail compilation. Discharged by a trybuild
  fixture with its pinned `.stderr`.
- Non-vacuity: each negative case asserts a precondition (the withheld spelling
  is supplied) so a parser that silently accepted it would fail the test.

## Outcomes & retrospective

Delivered the three requested items plus the strict nested `cli(…)` namespace.
The parsed spelling is a named `Spelling<T>` enum rather than the
`Option<Option<T>>` the plan named: clippy's `option_option` is denied in this
repository, and the enum states the three meanings more plainly than the nested
option did.

Some existing tests and two trybuild `.stderr` files changed because the
`project_root_from` diagnostic now names the spelling opt-out as well as
`skip_cli`. That is a deliberate message change, not a behavioural one.

## Revision note

Revised during implementation: the `Spelling<T>` enum replaced the planned
`Option<Option<T>>`, the guide example uses the plural field from the issue, the
`config_path` rejection moved into the root derive, and the opt-out tests are
tables. The Progress list records the gate evidence and each review round; the
open items are the remaining hosted review, the readiness transition, and the
merge.
