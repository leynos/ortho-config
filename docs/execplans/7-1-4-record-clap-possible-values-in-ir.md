# 7.1.4 Record clap's possible values in the documentation IR

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: Implemented, in review on PR #815. The user approved implementation on
2026-12-26.

Branch: `7-1-4-record-clap-possible-values-in-ir`

Roadmap item: `7.1.4` in `docs/roadmap.md`.

Initial planning base: `888a2798cfa0b73db086b5a277c2f612b11c1b40` (then
`origin/main`).

Coordination base: `0c0dad9bf` on 2026-12-26. See D11 for the version decision.

## Purpose / big picture

OrthoConfig derives a documentation intermediate representation (IR) from Rust
configuration structs. `cargo-orthohelp` turns that IR into human documentation
and a compact, machine-readable *agent context*. The vocabulary policy reads
`AgentInput.enum_values` to recommend `--json` when an option named `--format`
or `--output` declares JSON as a possible value.

Today, an author can declare an ordinary clap enum without an OrthoConfig value
override:

```rust
#[derive(Clone, clap::ValueEnum)]
enum ExportFormat {
    Json,
    Yaml,
}

#[derive(clap::Parser, ortho_config::OrthoConfig)]
struct InfoCommand {
    #[arg(long)]
    output: Option<ExportFormat>,
}
```

Clap automatically selects the `ValueEnum` parser and accepts `json` and
`yaml`. Nevertheless, the derive currently emits no
`CliMetadata.possible_values` for this field because only
`#[ortho_config(value(type = "enum(...)"))]` supplies them. Agent context
consequently has no values, and the vocabulary rule stays silent. The roadmap
calls this an *unannotated clap enum*: it has no OrthoConfig `enum(...)`
annotation. It does **not** mean that `#[arg(value_enum)]` is required; clap
4.6.7 auto-detects the enum without that marker.

After this change, the documentation IR includes these `CliMetadata` fields.

```json
{
  "multiple": false,
  "possible_values": ["json", "yaml"]
}
```

The corresponding `AgentInput` includes the following fields. Only the IR
records whether the option accepts repeated values.

```json
{
  "value_type": "enum",
  "enum_values": ["json", "yaml"]
}
```

`check_vocabulary` can then report the off-policy `--output json` declaration
and its `--json` replacement. Existing explicit `enum(Json, Yaml)` overrides
remain verbatim, including casing and order. Booleans keep their existing
`true`/`false` handling. A free-form custom type with no declared values
remains silent.

The no-inference boundary is preserved by reading values from clap's selected
parser metadata, not by inferring them from a Rust type name. Extraction is
limited to fields that explicitly declare a clap `long` or `short` argument,
have no explicit `value_parser`, and have no OrthoConfig `value(type = ...)`
override. Those preconditions mean clap already requires a usable parser for
the field; the derive does not impose a new parser bound on docs-only or custom
parser shapes.

## Approved decisions

The user approved the following decisions. Each affects public metadata,
compatibility, or a predecessor design limitation.

- A1 (D1). Use clap's type-directed parser metadata for eligible fields.
  Do not require `#[arg(value_enum)]`, do not evaluate arbitrary `value_parser`
  expressions, and leave fields with an explicit parser silent unless an
  OrthoConfig `enum(...)` override supplies values.
- A2 (D2). Populate only the existing `CliMetadata.possible_values` field.
  Keep `FieldMetadata.value`, `AgentInput`, and the policy evaluators
  unchanged. The existing agent-context adapter performs the
  `Custom`-plus-values to `"enum"` projection.
- A3 (D4). Publish visible, canonical accepted names in parser order: call
  `PossibleValue::get_name`, exclude skipped variants and hidden values, and do
  not expand aliases. A hidden or alias-only `json` spelling remains a
  documented blind spot rather than leaking hidden values into human help.
- A4 (D5, D11). Choose the shared §12 rule before either implementation.
  Recommended L advances documentation IR from main's `2.1` to `2.2` here,
  preserving agent-context and policy-report schema `1`. Accept the changed
  input classifications and potential new deny findings explicitly.
- A5 (D6). Record the substantive contract in a new ADR allocated from the
  next number free on main and across open PRs. Append a short supersession
  amendment to ADR-0008. ADR-0036 is already allocated on main.

## Constraints

- Implementation begins only after explicit user approval of this plan.
- Planning changes are limited to
  `docs/execplans/7-1-4-record-clap-possible-values-in-ir.md`. The roadmap
  checkbox remains unchanged during planning.
- Roadmap 7.1.2 and 7.1.3 are merged at `fb7620d4c` and `888a2798c`. Their
  completed ExecPlans are historical evidence, not authorization to repeat the
  rule groups, shared exception matcher, glossary, or their fixtures.
- Do not infer values from field names, type names, variant identifiers, or
  absent metadata. Only values exposed by the eligible clap parser or an
  existing OrthoConfig `enum(...)` declaration may be reported.
- Any explicit `value(type = ...)` override suppresses type-directed extraction.
  Its current possible-value behaviour is preserved, including an empty or
  non-enum override. Boolean handling is also unchanged.
- An explicit `value_parser` suppresses extraction. Do not execute, quote, or
  statically guess its expression. An author who wants values published for
  such a field can retain the explicit OrthoConfig `enum(...)` override.
- Type-directed extraction requires all of the following: an explicit
  `#[arg(...)]` or `#[clap(...)]` attribute; a declared `long` or `short`
  spelling; no explicit parser or override; an ordinary, non-skipped field; a
  non-boolean leaf; and a scalar or recursively nested `Option<T>`/`Vec<T>`
  shape. Maps, positionals, flattened/subcommand fields, and unsupported
  wrappers are skipped without a new diagnostic.
- `#[arg(hide_possible_values = true)]` suppresses the list. Hidden
  `PossibleValue` records are filtered out; aliases are not expanded.
- Preserve the positional metadata and corrected switch semantics delivered
  by #753 under ADR-0036. Do not extend extraction to positional operands.
- Arbitrary `value_parser` introspection, per-value help, alias publication,
  per-value visibility schema, `hide_in_help` changes, and global-value case
  normalization are out of scope.
- Do not wire rule groups into `--check-agent-native` or
  `cargo orthohelp check` as part of 7.1.4. The maintainer assigned
  `check_json_mode` to full-scope check mode. [Decision D20 in #732][peer]
  assigns integration to whichever of 7.2.4 and 7.2.9 lands second.
  `PolicyInputs`, policy configuration, layered configuration precedence,
  locale negotiation, and diagnostics are unchanged.
- `ORTHO_AGENT_CONTEXT_SCHEMA_VERSION` and
  `ORTHO_POLICY_REPORT_SCHEMA_VERSION` stay `"1"`. `ORTHO_DOCS_IR_VERSION`
  moves to `"2.2"` under L. This item adds or removes no IR field.
- Generated code uses one clap instance through the doc-hidden
  `ortho_config::__private::clap` re-export. The helper accepts that instance's
  `&clap::builder::ValueParser`; no new dependency is authorized.
- No new bridge-backed test binary or nextest configuration change is
  authorized. Reuse `rstest_bdd`, `vocabulary_policy_e2e`, and
  `global_option_policy_e2e` where their existing contracts are relevant.
- Protected profile fields must continue to lose possible values at derive,
  agent-context, and human-renderer boundaries. Every redaction test needs an
  ordinary sibling that proves values were produced before projection.
- Existing explicit-override goldens and hand-built policy-report snapshots
  stay byte-identical except for deliberate IR-version updates.
- No Rust source file may exceed 400 lines. Every module starts with `//!`.
  Every assertion has a diagnostic message. Clippy and Whitaker findings are
  fixed, not silenced. `clippy.toml` limits functions to four parameters and 70
  lines; Whitaker's cognitive-complexity ceiling is 9.
- Production code does not read process environment state. Tests configure
  only child-process environments where a subprocess is already the boundary.
  No process-wide lock is introduced.
- Existing dependencies are sufficient: clap 4.x, `rstest` 0.28, `rstest-bdd`
  0.6, `insta` 1, `proptest` 1, `googletest` 0.14, `pretty_assertions` 1, and
  `trybuild` 1. No new dependency or toolchain pin is authorized.
- Completed ExecPlans and released migration guides remain historical and must
  not be rewritten. Update active design documents, the users' and developers'
  guides, ADR-0008 by amendment, the new ADR, unreleased migration notes, and
  the changelog instead.

## Tolerances (exception triggers)

The comparison base is `git merge-base HEAD origin/main` computed when
implementation starts. The ExecPlan file is excluded from every count,
including when it is edited in the same commit.

Categories use whole-file classification: code is `*.rs`, `*.feature`, and
`*.snap`; configuration is `*.toml`, `.config/**`, and `.github/workflows/**`;
documentation is other `*.md` files plus `CHANGELOG.md`. Limits are net lines
(additions minus deletions), independently enforced. Spare capacity in one
category does not offset another.

Use these commands from the repository root:

```bash
BASE=$(git merge-base HEAD origin/main)
git diff --name-only "$BASE" -- . \
  ':(exclude)docs/execplans/7-1-4-record-clap-possible-values-in-ir.md' | wc -l
git diff --numstat "$BASE" -- '*.rs' '*.feature' '*.snap' \
  | awk '{ added += $1; deleted += $2 } END { print added - deleted }'
git diff --numstat "$BASE" -- '*.toml' '.config/**' '.github/workflows/**' \
  | awk '{ added += $1; deleted += $2 } END { print added - deleted }'
git diff --numstat "$BASE" -- '*.md' 'CHANGELOG.md' \
  ':(exclude)docs/execplans/7-1-4-record-clap-possible-values-in-ir.md' \
  | awk '{ added += $1; deleted += $2 } END { print added - deleted }'
```

- Files: more than 35 non-ExecPlan files changed → stop and escalate.
- Code: more than 1,600 net lines → stop and escalate.
- Configuration: more than 16 net lines → stop and escalate.
- Documentation: more than 500 net lines, excluding ExecPlans → stop and
  escalate.
- Interface: any public or doc-hidden API beyond the listed helper and clap
  re-export, or a schema change beyond D11 option L → stop and escalate.
- Dependencies: any new crate, version pin, or extra feature → stop and
  escalate.
- Architecture: clap-command introspection, a custom autoref-specialization
  fallback, arbitrary parser evaluation, positional support, or CLI policy
  wiring → stop and re-plan rather than absorbing the new mechanism.
- Test infrastructure: a new nested-Cargo/bridge binary or nextest entry → stop
  and escalate.
- Iterations: the same focused test remains failing after three evidence-based
  repair attempts → stop, record the evidence, and escalate.
- Ambiguity: a second plausible reading of eligibility, hidden-value semantics,
  or compatibility would materially change the public contract → stop and
  present the alternatives.
- Time: there is no wall-clock limit. A healthy compiler queue is not a hang.
  Unhealthy build admission, rather than slow compilation, follows the host
  escalation policy.

Budget basis. The survey in `Context and orientation` estimates 700-1,000 net
code lines across the parser marker, docs-specific leaf resolver, hidden
helper, emission fallback, derive matrix, redaction, and two existing
end-to-end suites. The 1,600-line allowance adds roughly 60 per cent
contingency because the 400-line module cap can split fixtures and assertions.
The original file allowance was 28 against an estimated 20-24. Configuration
should be zero; 16 lines allows only an approved small manifest/test
registration, not a nextest target. Documentation is estimated at 300 lines
including the new ADR and migration notes, with 500 as the ceiling.

Historical evidence argues against a tighter allowance. Roadmap 7.1.2 estimated
1,720 net code lines, set a 2,400 limit, and landed at 3,586 across 46 files;
7.1.3 estimated 2,450, set 3,400, and landed at 6,761 across 61. Both overruns
were dominated by new rule-group oracles, mutation controls, and module splits.
This task has no new rule group, independent policy oracle, or new test binary,
so those costs are deliberately excluded. If they reappear, this estimate is
wrong and the work must be re-planned.

## Risks

- Risk: extraction accidentally runs for a docs-only custom type or an explicit
  custom parser and introduces a trait-bound compile failure. Severity: high.
  Likelihood: medium without the eligibility gate, low with it. Mitigation:
  record flag and explicit-parser metadata during parsing; add compile-pass
  controls for docs-only, custom-parser, and non-parser types.
- Risk: clap auto-detection differs from the assumed API shape.
  Severity: high. Likelihood: low; the resolved 4.6.7 source and upstream docs
  agree. Mitigation: EP-M0 is a small falsifiable probe before production
  edits; failure blocks EP-M1 and reopens the design.
- Risk: hidden values or aliases are published inconsistently with human help.
  Severity: medium. Likelihood: medium. Mitigation: D4 fixes visible canonical
  names only; a visible-plus-hidden-plus-alias fixture pins the choice and the
  migration note records the residual policy blind spot.
- Risk: `possible_values` changes agent `value_type` from a custom name or
  `"list"` to `"enum"`, affecting consumer comparisons and skill validation.
  Severity: medium. Likelihood: certain for newly populated fields. Mitigation:
  assert the projection and `CliMetadata.multiple` separately; document the
  change; do not silently rewrite the adapter or skill-validation semantics.
- Risk: an old cached IR omits newly available values.
  Severity: high. Likelihood: high without a version change. Mitigation: IR 2.2
  is part of the cache key; test cache separation and retain explicit cache
  controls for mixed tool versions.
- Risk: explicit override values are unioned with clap values or normalized,
  destroying the existing `Json`/`Yaml` evidence. Severity: high. Likelihood:
  medium. Mitigation: any override bypasses the fallback; exact assertions
  include a clap-only variant absent from the override.
- Risk: the new data changes policy findings, including counter-evidence for
  nested global options, so users see a new deny failure after upgrading.
  Severity: medium. Likelihood: certain for some declarations. Mitigation:
  exercise both JSON-present and JSON-absent sets and document migration impact
  rather than claiming byte-identical output.
- Risk: redaction passes vacuously because both protected and unprotected fields
  were empty before the feature. Severity: high. Likelihood: medium.
  Mitigation: require a populated ordinary sibling at each boundary and a
  seeded dropped-value control.
- Risk: test fixtures or support modules cross the 400-line cap.
  Severity: medium. Likelihood: medium. Mitigation: use a dedicated derive
  fixture, existing small fixture modules, and a `#[path]` submodule within an
  existing test binary if needed; never create a new binary merely for size.
- Risk: full gates compete for shared compiler and bridge resources.
  Severity: medium. Likelihood: medium. Mitigation: `scrutineer` runs gates
  sequentially with logs; queued compilation is normal; no parallel candidate
  gate or arbitrary timeout widening is permitted.

## Progress

- [x] (2026-12-09 02:03Z) Confirmed task 7.1.4, clean branch, dependency 7.1.2,
  and base `888a2798cfa0b73db086b5a277c2f612b11c1b40`; renamed the branch and
  set the Lody session title.
- [x] (2026-12-09 02:12Z) Three Wyvern reconnaissance tracks completed:
  derive/parser metadata, IR/agent-context flow, and policy/test infrastructure.
- [x] (2026-12-09 02:16Z) Firecrawl research checked clap's `ValueEnum`,
  `value_parser!`, `TypedValueParser::possible_values`, `PossibleValue`, and
  clap-derive expansion contracts.
- [x] (2026-12-09 02:32Z) Community-of-experts review completed by three pairs:
  architecture/alternatives, contracts/reliability, and
  performance/maintainability. Their type-safety, visibility, wrapper,
  compatibility, and non-vacuity findings are incorporated.
- [x] (2026-12-26) Compared #732 and #815 against main and agreed D11 with
  the 7.2.4 planner. Both implementations remain gated.
- [x] (2026-12-26) User approved A1–A5 and authorized implementation.
- [x] (2026-12-26) Rebased five planning commits onto verified main
  `0c0dad9bf`. Range-diff matched all five. Tasks 7.1.2 and 7.1.3 are complete.
  Tasks 7.1.4 and 7.2.4 remain open. The IR is still 2.1 and
  `clap_possible_values` still has no parser fallback. Proceed with standalone
  acceptance under D11 and recheck the companion implementation before landing.
- [x] (2026-12-27) `EP-M0` confirmed the base and observed the predicted
  parser output. See the probe under Artefacts and notes.
- [x] (2026-12-28) EP-M0 passed all gates on `ed4c98399` and committed
  as `7654777d8`. CodeRabbit reported no findings. Publication awaits the
  identity checks.
- [x] (2026-12-28) EP-M1 reproduced five empty-list failures with 11 controls
  passing. After implementing parser selection, all 22 expanded derive cases
  passed, including a custom parser with no default parser bound.
- [x] (2026-12-28) `EP-M1` Record explicit argument/parser metadata and emit
      eligible clap
  possible values with derive-level Red-Green-Refactor evidence.
- [x] (2026-12-28) Completed the EP-M2 focused experiments, including three
  seeded mutations. Adding the enum fields to the profile-enabled fixture
  affected three goldens. Moved the pair to the existing unsupported-profile
  fixture, which exercises the same projections. Retained all goldens.
- [x] (2026-12-28) `EP-M2` Prove behavioural, end-to-end, compatibility, and
      redaction
  contracts through existing harnesses.
- [x] (2026-12-31) `EP-M3` Record the ADR, migration, design, guide, and
      roadmap closure.
- [x] (2027-01-01) `EP-M4` Reviewed the complete diff and recorded local
  evidence. Track repair validation, hosted review and merge on PR #815.

## Surprises & discoveries

- (2027-01-01) On `7a832d246`, format, lint and type checking passed.
  Test warm-up exceeded the trybuild and bridge deadlines. The first bridge
  timeout left a marker blocking seven further cases. Verified the owner and
  children had exited and removed only that marker under the bridge lock.
  Prepared the matching trybuild child and both bridge fixture targets outside
  the timed suite. All three succeeded. Neither deadlines nor snapshots
  changed. Replayed all nine patches unchanged on `78dea2f25` for updated
  Python test requirements and CI actions. The documentation patch matched byte
  for byte before this entry.

- (2026-12-28) The root global fixture actually declares
  `#[arg(long, value_enum)]` on `output_format`. EP-M1 therefore owns the
  updated declaration check and fixture comment. The existing JSON finding
  should remain. The IR behaviour scenario now expects 2.2.
- (2026-12-28) Re-exporting the whole clap crate changed the compiler's
  suggested path for an unrelated parser trait in the localized parse test.
  Restrict the hidden clap re-export to parser construction and preserve the
  diagnostic fixture. See `/tmp/oc714-m1d-test.log`.

- (2026-12-27) At `c659de178`, formatting, format checks, and lint passed.
  Test warm-up failed before workspace tests. The trybuild child exceeded 900
  seconds and eight golden cases exceeded 480 seconds during generation (see
  `/tmp/oc714-m0-test.log`). No snapshot mismatch was reported. After checking
  the owner and process tree had exited, removed only the stale bridge marker
  under its lock. Replayed all five commits unchanged onto `ed4c98399` after
  #857. The clap version, task status, and producer remain unchanged. Repeat
  the gates with the populated build caches and existing deadlines.

- Observation: clap 4.6.7 auto-detects `ValueEnum` even without
  `#[arg(value_enum)]`; the marker is effectively inert for implicit parser
  selection. Evidence: the inspected clap-derive source, repository fixtures,
  and the architecture review. Impact: a marker-only design would not satisfy
  the roadmap; D1 uses the selected parser instead.
- Observation: calling `value_parser!` indiscriminately would reject currently
  valid docs-only and explicit-custom-parser types. Evidence: expert counter
  examples using config-only newtypes and `std::time::Duration`. Impact: D1's
  explicit-argument/no-explicit-parser gate and compile-pass controls are
  mandatory, not optional hardening.
- Observation: `GlobalOptionsFixtureConfig.output_format` has no explicit clap
  `long`/`short` attribute, so it is outside D1's eligibility rule and its
  current empty-value assertion stays unchanged. The motivating fixture in the
  users' guide does have `#[arg(long)]`. Impact: acceptance uses a new
  `Option<ExportFormat>` output on the existing vocabulary `info` subcommand,
  not a misleading change to the global-options fixture.
- Observation: `FieldMetadata.value` need not become `ValueType::Enum`.
  Evidence: `cargo-orthohelp/src/agent_context/input.rs` already maps non-empty
  `possible_values` to `"enum"` and copies them into `AgentInput.enum_values`.
  Impact: D2 avoids renderer and enum-representation churn.
- Observation: v0.12.0 emitted 2.0, but #753 (`1acf94fe9`, ADR-0036)
  already moved main to 2.1 for positional metadata and corrected clap
  semantics. Reusing that number cannot separate caches for unchanged packages.
  D11 supersedes the original 2.0 to 2.1 proposal. Use the tagged
  `ortho_config/src/docs/mod.rs` for release evidence. On `0c0dad9bf` the later
  metadata fix appears under 0.12.0 in `CHANGELOG.md`. Correcting that
  historical placement is separate work.
- Observation: clap `possible_values()` includes hidden values and canonical
  names but not aliases. Evidence: the resolved parser source and Firecrawl
  extracts. Impact: D4 filters hidden values to preserve the shared human/agent
  documentation boundary and explicitly leaves alias-only spellings silent.
- Observation: nested `Option`/`Vec` wrappers need a docs-specific leaf
  resolver; the default-inference helper accepts fewer shapes and emits a
  default-specific diagnostic. Impact: D1 uses recursive unwrapping parallel to
  existing value inference, with map/custom-collection cases skipped.
- Observation: existing policy property tests already quantify over arbitrary
  `AgentInput.enum_values`, and existing redaction tests clear the same IR
  slot. Impact: no duplicate property framework is introduced; new work
  concentrates on production eligibility and observable derivation.
- Observation: `docs/cargo-orthohelp-design.md` still contains a pre-7.1.2
  `PolicyInputs` bridge claim and stale IR release status. Impact: EP-M3 makes
  narrow corrections while editing that document; no completed plan is edited.
- Tooling note: `codegraph_reindex_workspace` timed out after 1,800 seconds.
  Existing `symbol_search`, pattern, impact, and context queries remained
  available. The fallback was existing-index queries plus per-document
  `codegraph_index_markdown` and known-path reads; no conclusion assumes a
  successful full reindex.

## Decision log

- (2027-01-01) CodeRabbit reviewed all 36 paths after all eight gates passed
  on `b29e81ab9`. Replayed ten patches unchanged on `8b917da5a`. The updated
  required-schema exports coexist with the hidden parser hooks. A factory
  returning a parser with only `Into<ValueParser>` reproduced E0271 at the
  derive. Use the conversion supported by clap's `ValueParserFactory`, keeping
  the helper signature unchanged. The regression fixture deliberately
  implements only `Into`. Implementing `From` would mask the defect. The
  expanded derive matrix passed all 22 cases, including both existing enums.

- (2026-12-31) Interpret the direction to continue after reporting the
  35-file requirement as covering the seven named EP-M3 documents only. Retain
  every line limit. Replayed all nine patches unchanged on `7a832d246`.
  ADR-0040 is free on that base and across 39 open pull requests, including the
  second page of files for #526.

- (2026-12-28) Test nested lists and nested options as parsed Rust types
  in the macro suite. The latter passed through the public derive but Clippy
  rejects a double option field. The former needs a clap feature outside the
  dependency budget. Keep the public mixed wrapper case and avoid lint
  suppression or a feature change.

- (2026-12-28) Borrow the parser in the single hidden helper. Clippy
  reported needless ownership in `/tmp/oc714-m1a-lint.log` because collecting
  names only reads the parser. The generated expression owns the temporary.

- (2026-12-28) The public type path in clap 4.6.7 is
  `clap::builder::ValueParser`. Use that path in the hidden helper and
  expansion. Keep D3's custom parser guard before CLI overrides. The explicit
  enum still reaches consumers through the separate field value type.
- (2026-12-28) EP-M1 currently uses 11 files. With 11 planned documentation
  files, six remain for EP-M2. The BDD steps module already has 394 lines.
  Requested a ceiling of 34 files to keep test coverage with its harnesses. The
  original ceiling applies pending approval.

- D1. Decision: extract values only for eligible explicit clap flags using
  `#krate::__private::clap::value_parser!(leaf)` and its `possible_values()`
  metadata. Explicit custom parsers and OrthoConfig overrides suppress the
  fallback. Rationale: this covers clap's actual auto-detected `ValueEnum`
  behaviour without inferring names or imposing bounds on unsupported fields.
  Rejected alternatives: marker-only extraction (misses the motivating case),
  hard `T: ValueEnum` bounds (rejects valid clap shapes), indiscriminate parser
  probing (breaks docs-only/custom types), and arbitrary command/parser
  evaluation (larger side-effect and compatibility surface).
- D2. Decision: populate only `CliMetadata.possible_values`; do not change
  `FieldMetadata.value`, `AgentInput`, or policy evaluators. Rationale: the
  existing adapter already performs the required projection. Only
  `CliMetadata.multiple` records repeatability. Schema 1 has no corresponding
  `AgentInput` field. A consumer using `"list"` to infer repetition loses that
  signal when a vector projects as `"enum"`. A2 requires accepting this
  limitation or reopening the agent contract before implementation.
- D3. Decision: preserve the current switch and custom-parser guards
  before fallback. For remaining flags retain existing boolean handling; any
  explicit OrthoConfig `value(type = ...)`; `hide_possible_values` suppression;
  then type-directed clap metadata. Rationale: author-supplied declarations
  must not be unioned, rewritten, or contradicted by a fallback.
- D4. Decision: return visible canonical accepted names in parser order.
  `PossibleValue::get_name()` supplies the spelling, skipped variants
  disappear, hidden records are filtered with `is_hide_set`, and aliases are
  not expanded. Rationale: the same string list feeds human help and agents;
  hidden values must not leak into help. Alias-only and hidden-only `json`
  spellings are residual policy gaps documented in the ADR and migration note.
- D5. Apply D11 option L if approved. Reusing an existing vector preserves
  the serialized structure, but readers can observe different classifications,
  help and findings for unchanged source. Give that change its own cache
  namespace. A major change would require incompatible meanings or shapes,
  neither of which the proposed mapping needs.
- D6. Decision: add a new ADR at implementation time and amend ADR-0008's
  limitation. Rationale: activation, precedence, visibility, wrapper, and
  versioning decisions are substantive and likely to outlive the
  implementation. Select the number in EP-M3 after checking `docs/adrs/` on the
  rebased main and in every open PR. For example, on 2026-12-26 #798 and #882
  already claim ADR-0037 and ADR-0039 respectively outside main.
- D7. Decision: put the small conversion helper and clap re-export under
  `ortho_config::__private`, not in the stable docs API. Rationale: generated
  code needs one clap instance and one tested conversion boundary. The helper
  takes `&clap::builder::ValueParser`, with generated
  `Into::<ValueParser>::into(...)` conversion. It is doc-hidden but public
  because macro expansion executes downstream.
- D8. Decision: reuse existing test targets and exact assertions rather than
  adding a bridge binary or a new snapshot family. Rationale: one vocabulary
  spawn already covers all modes; the existing agent-context BDD target owns
  generator scenarios; focused IR tests give clearer diagnostics than another
  golden file. Existing `insta` goldens remain the multivariant output guard.
- D9. No new standalone extraction proptest, Kani or Verus obligation.
  Rationale: source selection is a finite truth table and value conversion is a
  deterministic traversal of clap-owned metadata. Existing policy and redaction
  properties cover arbitrary values. A proof would restate clap or iterator
  contracts, not establish an independent semantic property of production code.
  Reopen if implementation adds cross-field ordering, merging, or validation
  logic.
- D10. Decision: use named `rstest` matrices, `googletest` shape assertions,
  `pretty_assertions` scalar comparisons, existing `insta` goldens, and
  targeted Red-Green-Refactor plus seeded mutations. Rationale: these methods
  reject the plausible defects without duplicating an independent policy oracle.

- D11. On 2026-12-26 the 7.1.4 and 7.2.4 planners agreed the matrix below
  and joint recommendation L. See
  [#732](https://github.com/leynos/ortho-config/pull/732),
  [its decision log][peer] (D11 and D19) and the [peer session][session]. This
  reconciles planning assumptions only. Approval of both plans and the shared
  rule remains open. No ADR is ratified here.

[peer]: https://github.com/leynos/ortho-config/blob/7-2-4-json-mode-stream-contract/docs/execplans/7-2-4-json-mode-stream-contract.md#decision-log
[session]: https://lody.ai/leynos/sessions/9cdbf3c5-a256-42bb-bcdd-a658ea7ba5ff

### Shared version decision and compatibility matrix

ADR-0003 assigns the IR to `ortho_config::docs`, agent context to
`ortho_config::agent_context` and reports to `cargo_orthohelp::policy`.
`docs/cargo-orthohelp-design.md` §12 owns IR evolution and report compatibility.
`docs/agent-native-cli-design.md` §8.2 governs the independent agent wire.
Section 12 calls for minor bumps for additive fields, yet the optional output
block in ADR-0023 shared the then unreleased 2.0. ADR-0013 also distinguished
optional data from changed existing values. Seek one explicit maintainer choice
before either implementation.

- **L (recommended)**. Advance the minor for compatible changes that alter
  output for unchanged inputs. An opt-in addition may inherit the minor when
  omission preserves the prior shape and defaults. Assess consumer semantics
  and cache coverage separately. Breaking IR contracts require a major review.
- **R**. Share one unreleased minor. Both would use 2.1 on this base. First
  change after release advances the minor. Unchanged path dependencies risk
  stale entries until forced regeneration or separate derive-identity work.
- **S**. Charge each change a minor. Either alone gives 2.2 and both give
  2.3. This separates both caches but forces a second regeneration and a change
  outside #732's tolerance. R or S requires revising both plans first.

Under L, V means eligible parser names populate the existing
`CliMetadata.possible_values` array and reach agent `enum_values`. J means
optional per-command `output.json_mode` on IR and agent context, omitted when
absent. All rows retain positional metadata and existing override paths.
Versions are IR, agent context and policy report respectively.

| State            | Versions    | Serialized evidence and consumer effect                  | Bridge cache                                      |
| ---------------- | ----------- | -------------------------------------------------------- | ------------------------------------------------- |
| Main `0c0dad9bf` | 2.1 / 1 / 1 | No J or V. The example remains custom with empty values. | Existing 2.1 keys                                 |
| 7.2.4 only       | 2.1 / 1 / 1 | J only. Old declarations stay unchanged.                 | Same namespace, changed source fingerprint misses |
| 7.1.4 only       | 2.2 / 1 / 1 | V only. Enum projection can change findings.             | Miss even for unchanged source                    |
| 7.2.4 then 7.1.4 | 2.2 / 1 / 1 | J and V. Stream declarations survive projection.         | Separate from 2.1 including J entries             |
| 7.1.4 then 7.2.4 | 2.2 / 1 / 1 | V and J. Enum evidence survives projection.              | Keep 2.2, changed source fingerprint misses       |

Neither item depends on the other. Roadmap prerequisites remain 7.1.2 and 7.2.3
respectively. Only #815 advances the minor. #732 inherits the version without
editing it. At EP-M0 compare the implementation base and release state with
this table. Stop and reconcile any unaccounted advance before editing. Never
reset a later version. The first implementation clarifies §12 and the second
verifies it. Both feature ADRs and amendments (ADR-0008 for values, ADR-0023
for streams) reference that rule without redefining it. Allocate distinct
numbers following D6. Leave #732's stderr framing, artefact references, preview
placement, names and no-inference decisions open, as well as A1-A5 here,
including parser introspection and visible names.

### Consumer limits and migration

The tool re-exports the IR in `cargo-orthohelp/src/schema/mod.rs`. Its Serde
readers ignore unknown object members, including within output, but may discard
them on reserialization. External closed schemas and exact version checks need
separate updates. Known IR enum tokens stay strict. Agent readers must ignore
unknown members under §8.2. No missing key default is implied for the existing
required IR vector. New Rust fields can break exhaustive literals even when
wire-compatible (§12.1). #732 owns that migration.

The adapter in `agent_context/input.rs` already projects non-empty values as an
enum while respecting explicit enums and boolean precedence. Consumers that
need repeatability must consult the IR. Document the loss of the list signal
and custom type name in migration guidance. Recheck skill validation,
vocabulary and global-option advice, scoped exceptions and deny-mode outcomes.
New string rule identifiers and results fit report 1. The stream checker reads
output declarations independently. Neither a JSON spelling nor a stream
declaration supplies the other. No combined schema change follows.

`cargo-orthohelp/src/main.rs` constructs the key hashed in `cache.rs` from
package fingerprint, root type, tool and IR versions, lockfile and disclosure
salt. The tool's version in the key does not validate the producer's payload.
Changes under fingerprinted source invalidate J entries, but external path
dependencies may change without changing the key. Use matched derive, library
and tool versions. Regenerate without `--cache` or `--no-build` after same-key
changes, then refresh localized IR, agent JSON, roff and PowerShell outputs.
Old files are not rewritten on upgrade. V can change both human renderers. J
alone must leave their text unchanged.

## Outcomes & retrospective

EP-M1 landed locally as `7ba9704eb` on the `ed4c98399` main baseline. All seven
gates passed in sequence (`/tmp/oc714-m1e-result`), including 21 public derive
cases. CodeRabbit reviewed all 15 changed paths without a finding. Dropping the
first choice, retaining hidden records, and ignoring the field visibility
toggle each failed the intended test. Each mutation was reversed and checked
against HEAD before the next experiment. Logs are
`/tmp/oc714-mutation-{drop,hidden,eligibility}.log`.

### D11 standalone handover

On this base the stream contract has not landed. The vocabulary fixture at
`tests/fixtures/orthohelp_fixture/src/vocabulary.rs` publishes `info.output` as
a single value with choices `json`, `yaml` in IR 2.2. The agent and policy
report remain at 1. The real vocabulary test and nine agent scenarios passed
(`/tmp/oc714-m2-vocab.log`). Warn and deny each saw five findings, the scoped
exception left four, and the explicit export override kept its casing. The
projection, cache and schema suites were among 743 passing library tests. Five
derive and 14 redaction-related behaviour tests passed
(`/tmp/oc714-m2-tests.log`).

In an isolated tracked-source copy, generate the vocabulary root at `en-US`,
then rename the JSON variant with `#[value(name = "canonical-json")]`. The
source change moved the cache key from prefix `8003aa01` to `04878842` and
`--no-build` reported a miss. After generation, copying the original valid IR
onto the new entry made `--no-build` reproduce the original choices. A default
run replaced the stale entry. Both cache flags then reproduced the regenerated
agent JSON byte for byte (`/tmp/oc714-cache.py` and `/tmp/oc714-cache.log`).
The second implementation owns combined D11 acceptance.

### Review and documentation

EP-M2 passed all seven gates (`/tmp/oc714-m2c-result`) and local review. PR 815
first published `887194904`. Both required platform checks passed. Replaying
eight commits onto `0b59bb19b` preserved every patch. Main's unconditional JSON
dependency did not change parser ownership. The rebased head passed all eight
gates including type checking.

CodeScene flagged repetition resolution in the long declaration builder and
branch count in choice selection. Separate private helpers now own those
decisions. The compile-pass matrix checks that the custom parser actually
publishes its long flag with no choices. The focused run passed all 21 cases.
The registered users' guide example now exercises automatic discovery.
Migration notes, developer guidance and the changelog accompany the review
repairs.

The original 28 files included four documents and 24 code and test files. EP-M3
adds [ADR-0040](../adrs/adr-0040-record-visible-clap-choices.md), the amendment
to ADR-0008, the contents index, three design documents and the roadmap. Only
item 7.1.4 and its two criteria close. The combined change uses 35 files
excluding this plan, with 739 net code lines, 171 net documentation lines and
no configuration changes. PR
[#815](https://github.com/leynos/ortho-config/pull/815) carries the final gate,
assessment and delivery evidence for each published revision.

## Context and orientation

The initial survey used `888a2798c`. On `0c0dad9bf` both roadmap items remain
unchecked. The current production path starts under
`ortho_config_macros/src/derive/`.

1. `parse/clap_arg/` records custom parsers. Reuse the resolved long and
   short names, positional, takes-value and custom-parser facts in
   `generate/docs/fields/clap_surface.rs::ResolvedClapArg`.
2. `generate/docs/fields/cli.rs::clap_possible_values` returns no values
   for switches or custom parsers before consulting boolean handling or
   `tokens.rs::build_possible_values`. Preserve these guards and the separate
   generated-parser path. Explicit enum types still inform the adapter.
3. `ortho_config/src/docs/ir/field.rs` owns `CliMetadata.possible_values` and
   `ValueType`. `ortho_config/src/docs/mod.rs` owns IR version `2.1` on main.
4. `ortho_config/src/lib.rs::__private` is the existing doc-hidden macro support
   boundary. It is 365 lines at this base, so a dedicated child module is
   preferable to growing the root for anything beyond the small re-export.
5. `cargo-orthohelp/src/agent_context/input.rs` maps non-empty
   `CliMetadata.possible_values` to `AgentInput.enum_values` and
   `value_type: "enum"`; explicit `ValueType::Enum` and boolean handling take
   their existing paths. No production change is required there.
6. `cargo-orthohelp/src/policy/rules/vocabulary.rs` and
   `policy/rules/global_options.rs` consume `AgentInput.enum_values`.
   `skill_validation/surface.rs` reads the projected `value_type`, making the
   migration impact caller-visible as well as generator-visible.
7. `ortho_config/src/docs/profile_redaction/mod.rs` clears
   `cli.possible_values`. `cargo-orthohelp` localizes `cli` verbatim, and its
   PowerShell renderer consumes both possible-value sources; hidden values must
   therefore be removed before IR emission.

Relevant current tests and fixtures are:

- `ortho_config/tests/docs_ir_fields.rs` for field metadata and boolean values;
  a new top-level `docs_ir_possible_values.rs` avoids disturbing its fixture
  counts and needs no manifest stanza.
- `ortho_config/tests/docs_profile_redaction.rs` for an ordinary/protected
  sibling pair at the derive boundary.
- `cargo-orthohelp/src/agent_context/tests.rs` for the existing custom-type
  possible-value projection.
- `tests/fixtures/orthohelp_fixture/src/vocabulary.rs` and
  `cargo-orthohelp/tests/vocabulary_policy_e2e.rs` for one real bridge spawn
  and every policy mode. The `export` field keeps capitalized override
  evidence; the new `info.output: Option<ExportFormat>` supplies the
  no-override case.
- `cargo-orthohelp/tests/features/orthohelp_agent_context.feature`, registered
  in `tests/rstest_bdd_support/behaviour/scenarios.rs`, with subprocess support
  in `steps_agent_context.rs`. A vocabulary-root `When` and semantic `Then` can
  reuse the existing `rstest_bdd` binary without a golden update.
- `cargo-orthohelp/tests/global_option_policy_e2e.rs` and
  `tests/fixtures/orthohelp_fixture/src/global_options.rs` remain compatibility
  controls. The unmarked root field is outside the explicit-flag gate; a nested
  explicitly flagged JSON-absent field may be used only if its expected
  assertions are made non-vacuous.
- Existing hand-built report snapshots under
  `cargo-orthohelp/src/policy/rules/snapshots/` and agent-context goldens under
  `cargo-orthohelp/tests/golden/` must not change merely to accommodate the new
  producer. IR-version fixtures are reviewed separately for the deliberate 2.2
  change.

Initial file-size survey (remeasure at EP-M0):
`derive/generate/docs/fields/mod.rs` is about 346 lines, `value_types.rs` 342,
`derive/parse/clap_attrs.rs` 307, `ortho_config/src/lib.rs` 365,
`vocabulary_policy_e2e.rs` 287, and `global_option_policy_e2e.rs` 384. Put
parser-source policy and leaf resolution in focused sibling modules, keep the
hidden helper in a child of `__private`, and split an e2e assertion module by
`#[path]` only if the same binary would cross 400 lines.

The current Makefile confirms `make check-fmt` (Rustfmt and pinned mdtablefix),
`make lint` (rustdoc, Clippy, Whitaker, docstring coverage), `make test`
(warm-up, boundary preparation, locked fetch, all-target/all-feature Cargo
tests, then pytest), `make markdownlint` (Markdown plus spelling), and
`make nixie`. Rust doctests are not in `make test` or `make lint`.

Read these documents before implementing, using the facts above rather than
re-deriving them: `docs/agent-native-cli-design.md` §§3, 5, 8.1, 8.2;
`docs/cargo-orthohelp-design.md` §§2.2, 2.3, 3.5, 6.3.1, 12;
`docs/clap-dispatch-and-ortho-config-integration.md` for the clap boundary;
`docs/cli-localization-design.md` §4 (possible values are not localized prose);
`docs/design.md` §§1-3, 4.20, 9; `docs/developers-guide.md` derive ownership,
Clap inference, policy tests, and nextest serialization;
`docs/reliable-testing-in-rust-via-dependency-injection.md`;
`docs/rust-doctest-dry-guide.md`; `docs/rust-testing-with-rstest-fixtures.md`;
and `docs/complexity-antipatterns-and-refactoring-strategies.md`.

Load `execplans`, `rust-router`, then `rust-types-and-apis` and
`rust-unit-testing` as needed, `codegraph-mcp`, `nextest`,
`en-gb-oxendict-style`, and `arch-decision-records`. `kani` and `verus` were
loaded during planning and rejected for this obligation by D9; do not add proof
scaffolding to make them relevant.

Upstream contracts checked through Firecrawl: clap's
[`ValueEnum`](https://docs.rs/clap/latest/clap/trait.ValueEnum.html),
[`value_parser!`](https://docs.rs/clap/latest/clap/macro.value_parser.html),
[`TypedValueParser::possible_values`](https://docs.rs/clap/latest/clap/builder/trait.TypedValueParser.html#method.possible_values),
and
[`PossibleValue`](https://docs.rs/clap/latest/clap/builder/struct.PossibleValue.html).
The clap-derive source confirms `value_variants()` preserves display order and
`to_possible_value()` supplies canonical names or `None` for skipped variants.
The resolved 4.6.7 sources were also checked locally during reconnaissance.

## Conformance basis

No Terms of Reference document exists for this task. Upstream artefacts were
inspected at `888a2798cfa0b73db086b5a277c2f612b11c1b40` unless noted:

- `docs/roadmap.md` 7.1.4: `RM-values` (represent clap `ValueEnum` variants and
  `possible_values` in documentation IR and agent context so the
  `--format`/`--output` rules can see them) and `RM-no-infer` (report a value
  only when metadata declares it).
- `docs/agent-native-cli-design.md` §5: `DES-gap` (the current silent
  unannotated-enum gap); §8.1: `DES-no-infer` (never infer from names or absent
  data); §8.2: `DES-agent-compat` (additive schema-v1 population is allowed,
  changing meanings needs review).
- `docs/cargo-orthohelp-design.md` §§2.2-2.3: `DES-ir-fields` (existing value
  and possible-value fields); §12: `DES-ir-version` (minor additive evolution,
  explicit legacy defaults).
- ADR-0003: `ADR-ownership` (documentation IR and agent context are sibling
  contracts with independent owners and explicit defaults).
- ADR-0013: `ADR-existing-fields` (a change to existing CLI metadata needs a
  deliberate version decision).
- ADR-0008 and historical 7.1.2 ExecPlan D11: `ADR-old-limit` (values formerly
  reach policy only through `enum(...)`). EP-M3 supersedes this limitation; it
  does not edit the completed ExecPlan.
- ADR-0035: `ADR-declared-evidence` (declared values are policy evidence and
  omission remains silent). This task does not add glossary value-set
  comparison or change that rule group.

Baseline gaps are `GAP-producer` (eligible clap values never enter IR),
`GAP-cache` (old IR can be reused after a derive-only change), and
`GAP-guidance` (users are told the override is the only route).

Trace links:

```plaintext
RM-values -> DES-gap, DES-ir-fields -> D1, D2 -> EP-M1, EP-M2 -> docs_ir_possible_values, vocabulary_policy_e2e
RM-no-infer -> DES-no-infer -> D1, D3, D4 -> EP-M1 -> explicit_parser_and_docs_only_compile_pass_controls
DES-agent-compat, ADR-ownership -> D2, D5 -> EP-M2 -> legacy_ir_and_agent_context_compatibility
ADR-existing-fields, GAP-cache -> D5, D11 -> EP-M1, EP-M2 -> ir_2_2_cache_separation
ADR-old-limit, GAP-guidance -> D6 -> EP-M3 -> new ADR, ADR-0008 amendment, users-guide update
DES-declared-evidence -> D2, D4 -> EP-M2 -> json_present_and_json_absent_policy_cases
```

At every milestone, check the assigned requirements, current design, upstream
assumptions, public interfaces/dependencies, wire or trust boundaries, and
these trace links. Any unapproved departure sets Status `BLOCKED` and returns
to the user with options.

## Verification plan

The obligations below shaped the API before implementation. In particular,
compile safety requires the eligibility gate; hidden-value handling belongs in
the single conversion helper; and override precedence must be decided before
emission, not recovered in the agent-context adapter.

### Abstract model

For a field `f`, let `leaf(f)` recursively remove `Option<T>` and `Vec<T>`.
Maps and other wrappers have no eligible leaf. Let `eligible(f)` hold exactly
when `f` is a published value-taking CLI flag with an explicit clap `long` or
`short`, is not boolean, has no OrthoConfig value override, has no explicit
`value_parser`, does not set `hide_possible_values`, and has a supported leaf.

The source function is:

```plaintext
values(f) =
  [],                                  if a clap switch or custom parser
  existing_bool_values(f),             if f uses the existing boolean path
  current_override_values(f),          if f has any value(type = ...) override
  [],                                  otherwise, when not eligible(f)
  visible_canonical_names(parser(f)), otherwise
```

`parser(f)` is `clap::value_parser!(leaf(f))` converted into the same clap
instance's `ValueParser`. `visible_canonical_names` collects `get_name()` in
iterator order and drops records whose `is_hide_set()` is true. A parser that
returns `None` from `possible_values()` yields `[]`.

`FieldMetadata.value` is not an input to `values(f)` except for preserving the
existing override and boolean behaviour; it is never rewritten. The existing
agent-context projection is then applied. Redaction is a later projection that
must remove these values for protected fields.

### Behavioural contracts, invariants, and lemmas

- `INV-eligible`: parser probing occurs if and only if `eligible(f)` is true.
  Docs-only, explicit-parser, positional, map, skipped, and boolean fields do
  not acquire a parser bound.
- `INV-no-infer`: a parser declaring no values produces `[]`; no name or type
  spelling is converted into a value.
- `INV-precedence`: every explicit override reproduces its current values and
  casing; no clap values are unioned with it.
- `INV-clap-fidelity`: output order matches parser order; skipped and hidden
  values are absent, canonical renames survive, and aliases are not expanded.
- `INV-wrappers`: scalar and recursively nested `Option`/`Vec` use the same leaf
  values. Unsupported shapes remain compilable and empty.
  `CliMetadata.multiple` remains independent of the projected value type.
- `INV-projection`: non-empty IR possible values reach agent `enum_values`
  unchanged; `value_type` follows the existing adapter, including `"enum"` for
  affected custom/list types. Legacy empty lists stay empty.
- `INV-redaction`: an ordinary sibling can publish values while a protected
  field publishes none at derive, agent-context, and human-renderer boundaries.
- `INV-policy`: an eligible no-override `--output` accepting `json` produces the
  vocabulary finding; a path-typed or explicitly non-JSON declaration does not.
  Adding values never invents a finding for a field with no declared values.
- `INV-version`: under L, IR advances from 2.1 to 2.2 exactly once.
  Agent and report stay at 1. Verify D11's old shapes and cache separation.
- `L-leaf`: recursive `Option`/`Vec` unwrapping terminates at the same scalar
  type clap uses for value selection; unsupported shapes do not reach the macro.
- `L-source`: the source function is deterministic and has no side effect beyond
  constructing the author-selected type parser and reading its metadata.
- `L-single-owner`: visibility/canonical-name conversion exists only in the
  hidden runtime helper; macro code decides eligibility, not string semantics.

### Axioms (trusted, not verified here)

- `AXIOM-clap-selection`: for an eligible field, clap's derive and the generated
  `value_parser!` select a compatible parser and expose declared possible
  values through the public API. EP-M0 probes this; derive/e2e tests exercise
  it.
- `AXIOM-clap-values`: `value_variants()` order, `to_possible_value()` naming,
  `get_name()`, `is_hide_set()`, and skipped-variant behaviour follow clap's
  public contract. These are not re-proved internally.
- `AXIOM-single-clap`: the consumer resolves one compatible clap 4.x instance
  for its types and the OrthoConfig re-export. A conflicting duplicate clap
  identity is outside the supported generated-code boundary.
- `AXIOM-serde`: existing serde defaults and unknown-field behaviour permit the
  versioned payload compatibility described above; no new field relies on it.
- `AXIOM-parser-purity`: clap built-ins and `ValueEnum` metadata are cheap and
  side-effect free. A custom `ValueParserFactory` is author code and may affect
  metadata generation; this coupling is documented rather than hidden.

### Methods per obligation

- `INV-eligible`, `INV-no-infer`, `L-leaf`: use an `rstest` derive fixture in
  `ortho_config/tests/docs_ir_possible_values.rs`. Include scalar, `Option`,
  `Vec`, `Option<Vec>`, `Vec<Vec>`, `Option<Option>`, a map, a custom
  collection, a docs-only custom type, an explicit custom parser on a type with
  no default parser, a positional `#[arg]`, `skip_cli`, and a `FromStr`-only
  type. Expected evidence: the no-override clap enum cases are empty before and
  populated after; unsupported shapes compile and remain empty throughout.
  Non-vacuity: two enum types with different values prevent a shared constant
  from passing; the custom-parser compile-pass case rejects the trait-bound
  regression directly.
- `INV-precedence`: the same suite includes an override whose casing differs
  from clap's and which omits a clap-only variant, plus `string`, `enum()`,
  `list(enum(...))`, boolean, explicit parser, and `hide_possible_values`
  cases. The existing vocabulary `export.format == ["Json", "Yaml"]` remains
  the real pipeline guard. An empty-override case has a populated sibling.
- `INV-clap-fidelity`, `L-single-owner`: unit-test the helper with a derived
  enum carrying default kebab-case, `rename_all`, explicit `name`, `skip`,
  `hide`, and `alias`, plus a manual implementation returning `None` and an
  empty implementation. Expect visible canonical names only, in order. A
  temporary mutation that removes the hidden filter must fail the hidden case;
  one that drops a value must fail the exact-list assertion.
- `INV-projection`: retain and run the existing custom-type adapter test. Add a
  repeated-enum case with `CliMetadata.multiple == true` in IR. Assert that the
  serialized agent input has `value_type == "enum"`, the same choices and no
  `multiple` key. Legacy 2.0 IR with `[]` and agent JSON without `enum_values`
  must read as empty; populated 2.2 data transforms successfully. Use
  `pretty_assertions` for scalar equality and `googletest` for collection shape.
- `INV-policy`: extend `vocabulary_policy_e2e.rs` with
  `info.output: Option<ExportFormat>` using `#[arg(long)]`. Before the fix the
  fixture has four findings and empty values; after it has five, with the new
  `--output` finding and values `["json", "yaml"]`. The existing path-typed
  `export.output` remains silent and `export.format` keeps `["Json", "Yaml"]`.
  Scoped-exception counts move exactly by the new finding, not by a replacement
  of the old behaviour.
- `INV-redaction`: extend `docs_profile_redaction.rs` with a protected and an
  ordinary `ValueEnum` sibling. Assert the ordinary values first, then
  protected absence at derive. Exercise the same fixture through agent-context
  and the existing human-output redaction path; absence of a unique visible
  sentinel is checked only after proving the sibling produced it.
- `INV-version`: update version-sensitive fixtures deliberately, test cache key
  inequality, and run existing schema and golden suites. A 2.0-shaped payload
  remains valid and 2.2 requires no new serialized field. Do not rewrite the
  released v0.12.0 migration guide. Even when first, verify a fingerprinted
  source edit misses, then seed a valid stale entry under an unchanged key and
  prove a fresh run without either cache flag replaces it. Use isolated fixture
  copies, keeping the shared Cargo cache.
- Existing multivariant output: run the current `insta` golden and policy
  snapshot suites. No new snapshot is required for one short vector; exact
  semantic assertions are stronger. Accept only the deliberate IR-version or
  new-fixture changes after inspecting the diff.
- Negative controls: after a green focused run and a committed plateau, make a
  temporary one-line production mutation that drops a value, then one that
  ignores the eligibility gate. The focused tests must fail for the named
  reason. Reverse only that patch with `git apply -R`, verify the source
  matches the plateau, and remove any generated regression artefacts before
  full gates.

Commands and expected results are in `Concrete steps`. Red tests must fail on
observable missing values or missing findings, not only on missing helper
symbols. Green requires every named case to pass with warnings denied.

### D11 combined acceptance and handover

At EP-M0 inspect the actual landing base for #732's implementation. A merged
plan alone does not count. The first implementer records standalone tests,
fixture location, version and cache evidence in the handover. The second owns
all combined tests and migration checks. If this is #815, include them in EP-M2
and EP-M3 within the existing file and line ceilings, reassessing the budget
before work. If both start separately, refresh the second branch on the first
implementation and rerun acceptance before landing.

1. Extend `tests/fixtures/orthohelp_fixture/src/vocabulary.rs` on the same
   `InfoCommand` with the eligible `--output` and a complete approved J
   declaration. Use `cargo-orthohelp/tests/vocabulary_policy_e2e.rs` in its
   existing cache group. Run real derive and bridge generation for a fixed
   locale. Inspect raw cached `DocMetadata` through the schema re-export,
   localized IR and agent context. Check V order and spelling, J members,
   existing output fields, positional defaults and override casing. Pair an
   ordinary value with a protected sentinel and verify redaction removes only
   protected evidence while J survives. Check roff and PowerShell for visible
   values and sentinel absence. Exercise schema round trips and snapshots. JSON
   Schema emission is deferred by §8.2.
2. Assert the five vocabulary findings and scoped control below. Invoke
   `check_json_mode` separately in the library. Require a clean complete
   declaration, then remove a required member to provoke its finding without
   changing vocabulary. Removing only V must lose the extra flag finding
   without altering J. Assert `AgentContext.schema_version` and
   `PolicyReport.version` equal `"1"` and verify summary counts. Keep these
   library assertions independent of 7.2.9. D20 owns real-process coverage for
   the combined check report. Its totals include other rule groups and must not
   be compared with vocabulary-only counts.
3. Retain 2.0 and pre-feature 2.1 documents with `possible_values: []`,
   absent J and optional positional data, plus legacy agent and report
   payloads. Test missing agent `enum_values` and unknown optional members with
   a prior-shape reader. Check known fields survive. Compare emitted IR with
   the owner constant and separately with the numeric major/minor expected from
   the base and matrix. A constant-only comparison cannot catch a downgrade.
   Check the 2.1 to 2.2 transition here and inheritance in #732. Use the
   approved base as a numeric floor for ongoing regression tests.
4. Vary only IR version in `CacheKey` and assert distinct hashes. Vary only a
   fingerprinted J declaration and demonstrate a miss. With only the old entry
   present, `--no-build` must fail for the new key. Rebuild, then compare
   repeated fresh generation and a warm hit byte for byte per deterministic
   artefact with fixed inputs. Check that the new evidence is present, so
   identical stale output cannot pass.
5. Compose the existing output generators with empty and populated visible
   vectors, J absence and valid member combinations, and protected or ordinary
   fields. In a bounded in-memory `proptest`, compare each projection with its
   independent expected fields after Serde round trip, redaction and bridge
   mapping. Varying one surface must preserve the other. Seed dropped J,
   dropped V and reverted version defects and require each test to fail. Keep
   subprocesses outside the generator.

### Property testing decision

No standalone extraction property is required. The source-selection domain is a
finite matrix that the `rstest` cases enumerate, and clap owns the generated
sequence semantics. The existing vocabulary/global-option property suites
already test arbitrary value lists and exceptions; existing agent-context and
redaction properties test transport/projection. A generator for those same
values would measure third-party behaviour or duplicate existing coverage.

This is the written scope statement required by the verification-selection
policy: each new source branch has a concrete positive and negative case, and
seeded mutations prove the tests can fail. If implementation introduces
cross-field merging, normalization, or ordering beyond parser order, add a
property against an independent model before proceeding.

### Formal verification decision

Kani is not selected: there is no `unsafe`, arithmetic, bounded state machine,
or transition safety property. Verus is not selected: the only candidates are
finite source selection and straightforward iterator/filter behaviour over clap
metadata, with no independent unbounded semantic lemma. A standalone model
would restate the external trait contract and would not verify generated token
eligibility or the real bridge.

The existing profile-redaction proof remains relevant only at its documented
model boundary. This task does not alter that model or register a proof.
`make verus` is therefore not an acceptance command; executable derive,
agent-context, and renderer tests remain mandatory. No `assume`, `admit`,
trusted proof body, or speculative proof file is introduced.

### Suggested BDD features

Adopt one scenario in the existing
`cargo-orthohelp/tests/features/orthohelp_agent_context.feature`, run by the
existing `rstest_bdd` target. It exercises the real generator rather than the
in-memory vocabulary BDD suite, which cannot observe derive extraction.

```gherkin
Feature: Agent context command contract

  Scenario: ValueEnum possible values reach agent context without an OrthoConfig override
    Given a temporary output directory
    And the orthohelp cache is empty
    When I run cargo-orthohelp with format agent-context for the vocabulary fixture
    Then the info command's output input declares enum values "json,yaml"
```

Reuse the existing `When` argument builder and add only the vocabulary-root
selector and semantic `Then` needed. Link this scenario to `RM-values`, EP-M2,
and `INV-policy`. Do not add a second bridge binary or restate all vocabulary
unit cases as BDD scenarios.

## Plan of work

Every milestone with production changes follows Red-Green-Refactor. Every
milestone ends in a coherent committed plateau and runs the applicable gates
sequentially through `scrutineer`. Focused tests may run locally for the
red/green loop; full candidate gates are not run by implementation sub-agents.
EP-M2 adds no production behaviour: its new tests use seeded production
mutations as sensitivity evidence rather than pretending that tests added after
EP-M1 were initially red. Each milestone records evidence and performs the
conformance check before the next begins.

### `EP-M0` entry and falsifiable feasibility probe

Rebase onto the current `origin/main` without rewriting shared history.
Reconfirm that 7.1.4 is unchecked and 7.1.2/7.1.3 remain delivered. If the
metadata already exists or another task owns it, stop rather than repeating it.
Re-run the relevant CodeGraph impact queries and inspect any changed API, gate,
or test contract. Reallocate the ADR number only in EP-M3.

Give `alchemist` one minimal experiment, not a repository gate:

- Hypothesis: under the resolved clap 4.6.7, `value_parser!(Format)` for an
  auto-detected `ValueEnum` yields `json`, `yaml` in order, `String` yields no
  possible values, and conversion through `ValueParser::from` compiles.
- Fixture: a new empty scratch crate beneath `target/`, outside tracked source,
  using the workspace's shared Cargo cache and dependencies. Do not call rustc
  directly or alter `RUSTC_WRAPPER`.
- Prediction: the scratch command prints `json,yaml` then `none` and exits zero.
  A different result blocks EP-M1 and returns to the design.
- Cleanup: remove only the scratch crate after recording its manifest, source,
  command, output, and resolved clap version in `Artefacts and notes`.

Also check the hidden helper's proposed signature and the eligibility metadata
against the current parser implementation. No production edit is authorized in
this milestone.

### `EP-M1` explicit metadata and derive production

Requirements: `RM-values`, `RM-no-infer`, `GAP-producer`, D1-D4, D7, D10.

Red: add `ortho_config/tests/docs_ir_possible_values.rs` and focused helper
cases as described in `Verification plan`. Run
`cargo test -p ortho_config --test docs_ir_possible_values`; expect the
eligible ValueEnum rows to fail because `possible_values` is empty. Keep the
unsupported-shape rows as passing controls. Add the explicit-parser and
docs-only compile-pass cases so an indiscriminate implementation also fails.

Green:

1. Reuse `ResolvedClapArg` and extend the same attribute consumer only for
   missing `hide_possible_values` evidence. Test both clap attribute spellings
   with and without defaults. Retain custom-parser suppression even alongside
   overrides and check explicit enum projection separately.
2. Add a docs-specific recursive leaf resolver alongside the existing value
   inference helpers. It returns no leaf for maps/custom wrappers and never
   emits a default-inference diagnostic.
3. Add `ortho_config::__private::clap` and a small hidden child helper that
   accepts `&clap::builder::ValueParser` and returns visible canonical names.
   Generate `Into::<ValueParser>::into(value_parser!(leaf))`. Document the
   helper with a compile checked example.
4. Emit one vector expression in `clap_tokens` via `clap_possible_values`.
   Preserve existing switch, boolean, explicit-parser and override results. Add
   the fallback only on eligible declarations.
5. Under L advance `ORTHO_DOCS_IR_VERSION` from `2.1` to `2.2` and update
   tests. Keep file and function sizes within their caps by placing the source
   policy in sibling modules rather than growing the hotspots.

Refactor: verify there is exactly one visibility/name conversion helper, no
second value inference path, no arbitrary parser evaluation, and no new public
stable API. Run the focused derive, parser, schema, and helper doctest suites.
Then run full gates and commit the plateau.

### `EP-M2` observable workflow, compatibility, and redaction

Requirements: `RM-values`, `RM-no-infer`, `INV-projection`, `INV-policy`,
`INV-redaction`, `INV-version`, D2, D4, D5, D8-D10.

Add `Option<ExportFormat>` with `#[arg(long)]` as `output` on the existing
vocabulary `InfoCommand`, fixing its default construction. Update
`vocabulary_policy_e2e.rs` to expect `["json", "yaml"]`,
`value_type == "enum"`, five findings in warn/deny, and four after the existing
scoped exception. The old `export` override and path output keep their exact
assertions. This is a test-only extension of EP-M1's already-red behaviour; its
sensitivity is proved by the seeded mutations below.

Adopt the BDD scenario in `orthohelp_agent_context.feature`, with a
vocabulary-root `When` and exact `Then` in `steps_agent_context.rs`. Keep the
existing `rstest_bdd` binary and avoid new golden output.

Add the ordinary/protected ValueEnum redaction pair and prove derive,
agent-context, and human-renderer outcomes. Re-run the existing adapter and
legacy payload suites, adding the missing repeated-value, 2.0/2.1/2.2, and
cache-key assertions. Keep `global_option_policy_e2e` unchanged where its field
is outside the explicit-flag gate; if a related fixture is made eligible,
update its values and expected policy outcome deliberately rather than letting
the snapshot drift.

Complete the D11 handover or combined checks. Record the first landing in
`Outcomes & retrospective` with its exact base, versions and test results.
Perform the two standalone seeded mutations specified in `Verification plan`
after committing the green plateau, confirm the intended failures, restore and
verify the source, and remove mutation artefacts. Run focused BDD/e2e/redaction
tests, then full gates and commit any test-only follow-up separately if
required.

### `EP-M3` ADR, migration, design, and roadmap closure

Requirements: `GAP-guidance`, D5-D6, D11 and all trace links.

- Add the new ADR using D6’s allocation check. Record D1-D5,
  rejected marker-only and indiscriminate alternatives, the supported wrapper
  matrix, hidden/alias limits, explicit-parser residual gap, and the formal
  verification decision. Index it in `docs/contents.md` and link it from the
  agent-native and cargo-orthohelp designs. Repeat the check before landing and
  update every reference if another feature has claimed the number.
- Amend ADR-0008 with a dated note that the old only-override limitation is
  superseded by this ADR; do not edit the historical 7.1.2/7.1.3 ExecPlans.
- Update `docs/agent-native-cli-design.md` §5 and §8.1: parser-declared values
  are metadata, eligibility and visibility are exact, hidden/alias-only values
  remain silent, and agent-context 1 can gain values with the documented
  `value_type` projection change.
- Update `docs/cargo-orthohelp-design.md` §§2.2, 2.3, 3.5, 6.4, 12, and 13 for
  the producer and IR 2.2 under L. Apply D11 to §12. Verify or correct the
  stale claim that IR 2.0 is unreleased and narrowly reconcile the old
  `PolicyInputs` bridge statement with the merged separate rule groups; do not
  reopen that implementation.
- Add a `docs/design.md` decision-log entry recording the source and
  no-inference rationale.
- Update `docs/users-guide.md`: remove the only-override claim, use an ordinary
  `ValueEnum` with `#[arg(long)]` in the tested example, explain when the
  override is still useful, and describe new deny-finding and `value_type`
  effects. Verify every tested-example registration.
- Update `docs/developers-guide.md`: document eligibility, hidden-helper
  ownership and reuse policy, the docs-specific leaf resolver, fixture/BDD
  coverage, and the prohibition on arbitrary parser evaluation. Note that
  possible values are protocol data, not localized prose; no change to
  `docs/cli-localization-design.md` is needed.
- Update `docs/unreleased-migration-notes.md` and `CHANGELOG.md`: IR 2.2 under
  L, possible-value and `value_type` changes, new policy
  findings/counter-evidence, hidden/alias limits, explicit parser silence,
  cache refresh, and the matching tool/library version recommendation. Do not
  rewrite released guides.
- Index this ExecPlan in `docs/contents.md`. Mark roadmap 7.1.4 and its two
  sub-bullets done only after EP-M1 and EP-M2 acceptance evidence passes.

Run Markdown formatting first, verify documentation examples and links, then
run all gates. Update this plan's Progress, Decision log, Outcomes, and
evidence before calling it complete.

### `EP-M4` final evidence and delivery

Inspect the complete diff against the implementation merge base, including all
fixtures, snapshots, ADR links, and generated files. Run the tolerance commands
and record totals without offsetting categories. Confirm no new dependency,
nextest target, positional claim, arbitrary parser evaluation, or unrelated
roadmap edit. Verify every changed example, command, and public identifier.

Run the final sequential gate set on a frozen HEAD and a clean tree. Publish
through the repository's authorized implementation workflow and hand off to
`pr-babysitting`; planning approval does not authorize merge. Recovery from a
failed review returns to the affected milestone without changing a completed
one silently.

## Milestones and plateaus

- `EP-M0`: base and feasibility established. Evidence: clean entry check and
  predicted scratch output. Recovery: delete the scratch crate and revise the
  design; there is no production diff. Remaining gaps: all implementation.
- `EP-M1`: eligible values appear in public derive IR without regressions.
  Evidence: `EV-M1` named derive matrix, compile-pass controls, helper doctest,
  schema tests, and full gates. Conformance: no unapproved interface,
  dependency, wire, or trust change; trace links current. Recovery: revert the
  milestone commit; previous IR behaviour is restored. Remaining gaps: real
  bridge policy and documentation. Compatibility: the proposed IR 2.2 semantic
  widening requires A4; no compatibility shim is added.
- `EP-M2`: real agent context, policy, BDD, legacy, cache, and redaction
  behaviour demonstrated. Evidence: `EV-M2` five-finding e2e, exact override
  control, BDD scenario, redaction siblings, D11 handover or combined tests,
  and mutation failures. Recovery: revert test/producer commits independently
  if possible; do not delete required tests to make a failure disappear.
  Remaining gaps: documentation and final delivery. Compatibility: migration
  notes are still required before closure.
- `EP-M3`: accepted contract and roadmap status match the code. Evidence:
  `EV-M3` ADR/design/guide inspection, documentation examples, and all gates.
  Recovery: revert documentation commits or correct stale references; do not
  edit historical plans. Remaining gaps: final review only.
- `EP-M4`: reproducible final evidence and review handoff. Evidence: `EV-M4`
  clean-tree gate logs, budget totals, full diff, and PR link. Recovery: fix
  the owning milestone and re-run only the required focused test before full
  gates.

## Concrete steps

Run from the repository root. Focused commands preserve their own exit codes;
when logged through `tee`, enable `pipefail` and inspect the log on failure.

Red and focused green loops:

```bash
cargo test -p ortho_config --test docs_ir_possible_values
cargo test -p ortho_config --test docs_profile_redaction
cargo test -p ortho_config_macros derive::generate::docs::fields
cargo test -p cargo-orthohelp --lib schema
cargo test -p cargo-orthohelp --lib cache
cargo test -p cargo-orthohelp --lib agent_context
cargo test -p cargo-orthohelp --lib policy::rules
cargo test -p cargo-orthohelp --test vocabulary_policy_e2e
cargo test -p cargo-orthohelp --test global_option_policy_e2e
cargo test -p cargo-orthohelp --test rstest_bdd -- orthohelp_agent_context
cargo test --doc -p ortho_config
```

Expected Red evidence for EP-M1:

```plaintext
test ...eligible_value_enum... ... FAILED
  expected possible values ["json", "yaml"], actual []
```

Expected Green evidence: the same named tests report `ok`, followed by
`test result: ok.`. Expected EP-M2 evidence is five vocabulary findings before
an exception and four after, with exact `Json`/`Yaml` override values retained.
No test count is hard-coded here because parameterization can change;
acceptance uses named scenarios and complete `test result: ok.` output.

Full candidate gates are run once per plateau by `scrutineer`, sequentially,
with this logging pattern:

```bash
set -o pipefail
PROJECT=$(get-project)
BRANCH=$(git branch --show-current)
make fmt 2>&1 | tee "/tmp/fmt-${PROJECT}-${BRANCH}.out"
make check-fmt 2>&1 | tee "/tmp/check-fmt-${PROJECT}-${BRANCH}.out"
make lint 2>&1 | tee "/tmp/lint-${PROJECT}-${BRANCH}.out"
make test 2>&1 | tee "/tmp/test-${PROJECT}-${BRANCH}.out"
cargo test --doc -p ortho_config 2>&1 | tee "/tmp/doctest-${PROJECT}-${BRANCH}.out"
make markdownlint 2>&1 | tee "/tmp/markdownlint-${PROJECT}-${BRANCH}.out"
make nixie 2>&1 | tee "/tmp/nixie-${PROJECT}-${BRANCH}.out"
```

Stop at the first non-zero status and read the cited log. Do not re-run a gate
merely to overwrite evidence; re-run only after a fix or to establish a clean
frozen-HEAD certificate. `make test` does not run Rust doctests. No nextest
configuration is expected, so `make test-workflow-contracts` is required only
if that scope changes (which itself requires escalation).

## Validation and acceptance

The work is accepted when all of these are observable:

- The dedicated derive fixture reports exact visible canonical values for every
  eligible scalar/`Option`/`Vec` case and no values for unsupported or explicit
  parser shapes. It compiles the docs-only and custom-parser controls.
- The vocabulary `info.output` input reports `value_type == "enum"`,
  `enum_values == ["json", "yaml"]` and no `multiple` key in agent context. The
  corresponding IR has `CliMetadata.multiple == false`. Vocabulary warn and
  deny each report five findings, and the scoped exception leaves four.
- `export.format` still reports exactly `["Json", "Yaml"]`, and path-typed
  `export.output` earns no finding. The clap-only variant omitted from an
  override never appears through a union.
- The adopted rstest-bdd scenario passes through the real generator. Existing
  hand-built policy snapshots do not change.
- Protected fields expose no new values while their ordinary siblings prove
  production occurred at every relevant boundary.
- D11 matches the approved matrix and the first implementation hands over
  or the second passes combined acceptance. Under L, IR 2.2 separates 2.1
  caches. Legacy 2.0, 2.1, agent and report payloads still deserialize. Agent
  context and policy report remain schema 1.
- Seeded dropped-value and eligibility mutations fail their named tests and are
  fully reverted before acceptance.
- `make check-fmt`, `make lint`, `make test`, the focused doctest,
  `make markdownlint`, and `make nixie` pass sequentially on the final clean
  HEAD. Any host-only or infrastructure failure is reported with its log and is
  not described as a green gate.
- The ADR, design, users'/developers' guides, unreleased migration notes,
  changelog, contents index, and roadmap agree with the delivered code. No
  completed task is repeated and no positional promise is made.

## Idempotence and recovery

Focused tests and gate commands are safe to repeat. Each milestone is committed
only after its required gates and can be reverted as a coherent unit. Do not use
`git checkout --` or a shared stash to discard experiment edits. For seeded
mutations, commit the green plateau first, reverse only the mutation patch with
`git apply -R`, and verify the file matches the plateau before continuing.

The scratch probe lives under `target/` and is removed after its transcript is
captured. Bridge tests use existing temporary directories and cache ownership.
An interrupted bridge build may leave a marker; confirm the recorded owner has
exited before following the repository's recovery procedure. Never kill other
agents' processes or create an isolated Cargo cache.

If a tolerance is reached, stop, record the threshold and alternatives in
`Decision log`, set Status `BLOCKED`, and await explicit direction. If `main`
advances, rebase and re-check code, ADR numbering, stale task status, and test
assumptions before replaying acceptance evidence.

## Artefacts and notes

- EP-M0 gate logs are `/tmp/oc714-m0b-*.log` for formatting and lint and
  `/tmp/oc714-m0d-*.log` for tests, doctests, Markdown and Nixie. Prebuilding
  the two fixture packages and trybuild child, then using one test thread,
  resolved nested timeouts. The packaged consumer also timed out in the
  compiler queue, then passed in 31.7 seconds with the populated cache. No test
  deadline changed. Review evidence is in `/tmp/oc714-m0-coderabbit.log`.
- EP-M1 focused evidence is in `/tmp/oc714-red.log`,
  `/tmp/oc714-green1.log`, and `/tmp/oc714-m1-focused.log`. Parser, field,
  schema and doctest suites passed. A dead-code warning on the skipped variant
  prompted a direct check of clap's omission precondition.

### EP-M0 feasibility probe

The scratch crate used the workspace lockfile and resolved clap 4.6.7. Running
the following command at the workspace root exited zero and printed `json,yaml`
then `none`. This confirms the conversion and inferred enum parser for the
tested types. The scratch crate can be removed after the run.

```bash
cargo run --offline --manifest-path target/oc714-probe/Cargo.toml
```

The scratch manifest was as follows.

```toml
[package]
name = "oc714-probe"
version = "0.0.0"
edition = "2024"

[workspace]

[dependencies]
clap = { version = "4.6.7", features = ["derive"] }
```

The executable used this source in `src/main.rs`.

```rust
//! Probe clap's type-directed possible-value metadata for documentation IR.

use clap::builder::ValueParser;

#[derive(Clone, clap::ValueEnum)]
enum Format {
    Json,
    Yaml,
}

fn main() {
    let parser = ValueParser::from(clap::value_parser!(Format));
    let names = parser
        .possible_values()
        .into_iter()
        .flatten()
        .map(|value| value.get_name().to_owned())
        .collect::<Vec<_>>();
    println!("{}", names.join(","));
    let string_parser = ValueParser::from(clap::value_parser!(String));
    if string_parser.possible_values().is_none() {
        println!("none");
    }
}
```

CodeGraph reported 19 direct impacts for `ResolvedClapArg`. The query for
`clap_possible_values` timed out. Direct inspection confirmed that
`clap_tokens` calls it and that custom parsers still bypass override values in
CLI metadata. Explicit enum types remain available to the adapter.

Record evidence by milestone, command, and revision here: the EP-M0 scratch
manifest/source/output, Red and Green test results, seeded-mutation failures
and restoration checks, gate log paths, IR compatibility results, budget
commands and totals, and final PR reference. Distinguish planning observations
from implementation evidence.

Planning evidence already obtained:

- Base and roadmap status: `HEAD == origin/main == 888a2798c...`; 7.1.4 is
  unchecked and 7.1.2/7.1.3 are merged.
- Research: three Wyvern reports and three revised expert-pair reviews; no code
  edits or repository gates were run by those teams.
- External contracts: Firecrawl extracts of clap `ValueEnum`, `value_parser!`,
  `TypedValueParser`, `PossibleValue`, and clap-derive expansion.
- Tooling fallback: full CodeGraph refresh timed out; existing graph queries
  and per-document indexing supplied the evidence instead. No unavailable skill
  was assumed to have run.

## Interfaces and dependencies

The only new doc-hidden public surface is conceptually:

```rust
// ortho_config/src/lib.rs::__private
pub use clap;

// ortho_config/src/__private/clap_values.rs (exact module path may follow
// the existing private-module convention)
#[must_use]
pub fn visible_canonical_values(parser: &clap::builder::ValueParser) -> Vec<String>;
```

Its contract is D4, with a Rustdoc example demonstrating a parser with no
values and one with visible values. The generated expression is equivalent to:

```rust
let parser = #krate::__private::clap::value_parser!(#leaf_type);
let parser = ::core::convert::Into::<#krate::__private::clap::builder::ValueParser>::into(parser);
let values = #krate::__private::visible_canonical_values(&parser);
```

The helper owns all `Option`-to-empty conversion, hidden filtering, canonical
name collection, and order preservation. It does not inspect fields, aliases,
configuration values, the environment, or the filesystem.

Macro-private interfaces record only syntax facts needed for eligibility:
presence of a clap `long`/`short`, explicit `value_parser`, and
`hide_possible_values`. A docs-specific recursive leaf resolver returns the
inner scalar type or no eligible leaf. The declared path in `cli.rs` emits one
vector expression without changing generated flags. These are internal changes
with no compatibility shim.

No IR, agent-context, policy-report, configuration, or locale type is added.
`FieldMetadata.value`, `AgentInput`, `check_vocabulary`,
`check_global_options`, and skill-validation APIs are unchanged. Existing
`ValueType::Enum` remains the override-driven representation.

Reuse policy: the hidden helper is solely the clap `PossibleValue` to IR string
conversion boundary. The macro owns eligibility; cargo-orthohelp owns IR to
agent projection; policy groups own findings. Do not add another name converter
or parser evaluator in a renderer or rule module. No new dependency is needed;
clap remains an existing non-optional `ortho_config` dependency.

## Revision note

- 2027-01-01. All eight gates passed for `968d9c6d3`. The follow-up review
  covered all 36 paths and requested documentation for the projection,
  compatibility, visibility and parser tests. Added those contracts alongside
  the fixtures and retained the existing changelog entry.

- 2026-12-31. Documented the seven-file extension for EP-M3, allocated
  ADR-0040 and recorded the standalone IR 2.2 outcome. PR #732 remains open.

- 2026-12-26. Corrected the IR-only repeatability examples and acceptance
  checks. Linked #732 D20 for the maintainer's check-mode decision.

- 2026-12-26. D11 supersedes the initial version proposal after #753.
  Added the joint matrix, §12 choice, second-implementer verification and
  migration duties. Aligned D6 with #732’s open-PR numbering check. The
  original decision gates remain open.

- 2026-12-09: initial self-contained draft after Wyvern reconnaissance,
  Firecrawl research, and three-pair community-of-experts review. The final
  design replaces marker-only extraction with a type-safe explicit-flag gate,
  suppresses explicit parsers and all OrthoConfig overrides, preserves
  `FieldMetadata.value`, filters hidden values without expanding aliases,
  proposed IR 2.1, and reused existing test targets. Remaining work is explicit
  user approval, then EP-M0; no implementation is authorized by this revision.
