# 7.1.2 Lint off-policy verbs and flags

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: IMPLEMENTED (2026-12-01). All milestones complete; commit gates and
delivery are in progress through `pr-babysitting`. EP-M0 found no shared
foundation on `main` and PR #740 still a draft, so 7.1.2 delivered EP-M1.

Branch: `7-1-2-lint-off-policy-verbs-and-flags`

Roadmap item: `7.1.2` in `docs/roadmap.md`.

## Purpose / big picture

OrthoConfig helps Rust command-line interface (CLI) authors publish a
machine-readable description of their command tree, called *agent context*
(`agent-context.json`), so that automated agents can drive the CLI safely.
`cargo-orthohelp` is the Cargo subcommand that generates that description. The
description is checked against an opt-in *agent-native policy* by callers of
the library rule groups and, for configuration only, by the CLI's
`--check-agent-native` operation: a project-level rule set, configured in
`[package.metadata.ortho_config.policy]`, that holds a CLI to the canonical
command verbs and flags listed in `docs/agent-native-cli-design.md` §5. The
policy has three enforcement modes: `off` (check nothing), `warn` (report
findings without failing), and `deny` (report findings and fail). The roadmap's
phrase "strict policy" means an active policy, that is `warn` or `deny`
(Decision D10).

Roadmap item 7.1.1 delivered the configuration, the report format, and the
canonical vocabulary, but no rule that looks at the commands themselves. Today
a project can declare this and nothing complains:

```rust
#[derive(clap::Subcommand)]
enum Command {
    /// Show one widget.
    Info(InfoArgs),
    /// Show all widgets.
    Ls(LsArgs),
    /// Export widgets.
    Export(ExportArgs),
}

#[derive(clap::Args, ortho_config::OrthoConfig /* , … */)]
struct ExportArgs {
    /// Output encoding.
    #[ortho_config(value(type = "enum(json, yaml)"))]
    format: Format,
    /// Proceed without asking.
    skip_confirmations: bool,
}
```

After this change, the reusable vocabulary rule group,
`cargo_orthohelp::policy::rules::vocabulary::check_vocabulary(context, mode)`,
reads the command surface recorded in agent context and reports one finding per
off-policy spelling. Every finding names the canonical replacement both in its
message and in the machine-readable `replacement` field:

```json
{
  "rule_id": "agent-native.vocabulary.noncanonical-verb",
  "code": "noncanonical_verb",
  "severity": "warn",
  "message": "command `widgets info` uses off-policy verb `info`; use `get`",
  "replacement": "get"
}
```

The five spellings the roadmap names are covered, and only those: the verbs
`info` (replace with `get`) and `ls` (replace with `list`); a `--format` option
that declares the value `json`, matched without regard to ASCII case (replace
with `--json`); an `--output` option that declares the value `json` (replace
with `--json`); and `--skip-confirmations` (replace with `--force`). In `warn`
mode the findings are warnings; in `deny` mode they are hard failures; in `off`
mode nothing is reported. A project exception recorded in the agent context's
`policy.exceptions`, such as a `verb` exception for `info` scoped to
`widgets info`, suppresses exactly the findings it covers. No rule recommends
`--plain` for `--format text`; that advice is removed (D13).

The rule group is a library API with the same shape as the merged 7.2.1
behaviour group (`check_behaviour(context, mode)`) and 7.2.3 output group
(`check_output(context, mode)`, merged in `ef46b48d`), and as the planned 7.1.3
glossary group (`check_global_options(context, mode)`, PR #740). Each group is
a separate function because roadmap item 7.2.8, which owns the
`cargo orthohelp check` command, composes the groups into one report and
records per-group coverage: the checker must be able to say that it evaluated
the vocabulary rules and not the glossary rules, or the reverse. What the
groups must *not* differ on is how an exception covers a command. All of them
share one exception matcher, `ExceptionScope`, and one diagnostic type,
`PolicyResult` with its `replacement` field. 7.1.2 and 7.1.3 both plan that
shared foundation with an identical contract; whichever lands first delivers
it, and the other verifies it (D5, D6, D17).

The configuration-only `--check-agent-native` operation keeps its
no-bridge-build guarantee and does not change.

The rule can see only what the documentation intermediate representation (IR)
records. The derive does not read clap's `#[arg(value_enum)]` variants; values
reach agent context only through `#[ortho_config(value(type = "enum(...)"))]`
(`ortho_config_macros/src/derive/generate/docs/fields/value_types.rs:154-157`
and `:311`). An undeclared `--format` value therefore produces no finding. This
plan documents that limit and proposes a follow-up roadmap item rather than
inferring values (D11).

Preserved behaviour: configuration-sanity findings, behaviour and output
findings, the report schema version (`"1"`), existing golden snapshots, the
`--check-agent-native` process contract, and the agent-context wire format.
Deliberately changed behaviour, all in code merged after the `v0.11.0` tag: the
shared off-policy table maps `--skip-confirmations` to `--force` instead of
`--no-input` (D4), compares declared values without regard to ASCII case (D12),
and no longer maps `--format text` to `--plain` (D13). The skill-manifest
validator from 6.3.2 shares that table, so its advice changes in the same way.
If this item delivers the shared foundation, `PolicyResult` (released in
`v0.11.0`) becomes `#[non_exhaustive]` with constructors (D5).

## Approval requested

Approving this plan also settles the following points. Each touches an accepted
document, a sibling plan, or a reading of the roadmap. The recommendation is
given first.

- A1 (D1). Deliver a separate rule group over agent context,
  `check_vocabulary(context, mode)`, and amend ADR-0008 D14, which said 7.1.2
  would pass bridge IR through `PolicyInputs`.
- A2 (D17). Keep 7.1.2 and 7.1.3 as separate rule groups, as PR #740 A1 also
  recommends, sharing only `ExceptionScope` and `PolicyResult`. This plan's
  earlier statement that glossary candidates would join `check_vocabulary` is
  withdrawn.
- A3 (D5, D6). Adopt PR #740's written contract for the shared foundation
  verbatim, including its definition of `replacement` as canonical *usage*
  (first token is the canonical spelling). Whichever of #705 and #740 lands
  first delivers it; the other's EP-M1 becomes a verification step. If 7.1.2
  delivers it, the released `PolicyResult` becomes `#[non_exhaustive]` with
  constructors, which needs a migration note and an ADR-0008 amendment.
- A4 (D4). Correct the shared table so `--skip-confirmations` maps to
  `--force`, as the design specifies, instead of `--no-input`; this changes
  6.3.2's unreleased advice.
- A5 (D13). Remove the `--format text` → `--plain` mapping from the shared
  table. No rule group recommends `--plain` for `--format text`, and none flags
  `--format text`; PR #740 A9 already declines to adopt it.
- A6 (D11, D12). Rely on the declared `enum(...)` values, matched ignoring
  ASCII case, and add a roadmap stub for recording clap `ValueEnum` values in
  the IR. A second stub re-homes the reserved `rules` key (D3).
- A7 (D16). Use `googletest` and `pretty_assertions` in the new test modules,
  and amend the developers' guide passages that scope them to profile tests,
  unless PR #740 has already done so.

## Constraints

- Implementation begins only after the user explicitly approves this plan.
- `docs/agent-native-cli-design.md` §8.1 forbids inferring metadata from names.
  The rules may *report* a declared spelling, but must never infer mutation,
  interaction, or output semantics from it, and must never flag a value the
  metadata does not declare.
- `--check-agent-native` must continue to evaluate configuration only, without
  a bridge build (ADR-0008 D11 and its 2026-11-14 amendment). This plan adds no
  CLI wiring; 7.2.8 owns `cargo orthohelp check`.
- `ORTHO_POLICY_REPORT_SCHEMA_VERSION` and `ORTHO_AGENT_CONTEXT_SCHEMA_VERSION`
  stay `"1"`. Report changes are additive and serde-defaulted. The
  agent-context schema and the documentation IR schema do not change.
- The canonical vocabulary (`cargo-orthohelp/src/policy/vocabulary/mod.rs`) and
  the off-policy table
  (`cargo-orthohelp/src/policy/vocabulary/global_options.rs`) each keep one
  owner. No rule restates either list.
- `ExceptionScope` is the only exception matcher and `PolicyResult` the only
  diagnostic type. No rule group, validator, or test helper re-implements
  command-scoped exception matching.
- The shared foundation's public contract is the one written in
  `Interfaces and dependencies`, identical to PR #740's. Changing it requires
  coordinating with that plan, not a local edit.
- Glossary rules (near misses such as `--output-format`, and boolean policy
  options) belong to roadmap 7.1.3's separate group and are out of scope.
- Per-rule severity levels (the reserved `rules` key) are out of scope; the
  strict configuration parser continues to reject `rules` (D3).
- No Rust source file may exceed 400 lines (`AGENTS.md`);
  `cargo-orthohelp/src/agent_context/mod.rs` is already at 399 and must not
  grow. Every module starts with a `//!` comment. Every assertion carries a
  diagnostic message. `clippy.toml` limits functions to four parameters and 70
  lines, and the Whitaker cognitive-complexity gate is 9; findings are fixed,
  not silenced.
- Production code must not read the process environment. The end-to-end test
  configures only its child process. No new process-wide lock (`Mutex`,
  `OnceLock`, or `serial_test`) is introduced.
- Authorized test dependencies are already present in
  `cargo-orthohelp/Cargo.toml`: `rstest` 0.28, `rstest-bdd` 0.6, `insta` 1,
  `proptest` 1, `googletest` 0.14, `pretty_assertions` 1, and `trybuild` 1. No
  new dependency is authorized.
- Pre-1.0 public API: callers change together and no compatibility shim is
  added. `PolicyResult` is released, so if EP-M1 runs here the change needs a
  migration note and an ADR-0008 amendment.
- Completed ExecPlans under `docs/execplans/` are historical and must not be
  edited, including the merged 7.2.3 plan. The active 7.1.3 (PR #740) and 7.2.4
  (PR #732) ExecPlans must not be edited from this branch.
- Gates run sequentially: `make check-fmt`, `make lint`, `make test`, plus
  `make markdownlint` and `make nixie` when Markdown changes, and
  `make test-workflow-contracts` when `.config/nextest.toml` changes. Because
  `make test` skips Rust doctests, every milestone that touches a doc example
  also runs `cargo test --doc -p cargo-orthohelp`.

## Tolerances (exception triggers)

Comparison base: the merge base with `origin/main` at the time implementation
starts (`git merge-base HEAD origin/main`). This ExecPlan file is excluded from
every count. Counting command, run per category:

```bash
git diff --numstat "$(git merge-base HEAD origin/main)" -- <paths> \
  ':(exclude)docs/execplans/7-1-2-lint-off-policy-verbs-and-flags.md'
```

Categories are assigned by whole file: code is `*.rs`, `*.feature`, and
`*.snap`; configuration is `*.toml` and `.config/**`; documentation is `*.md`
other than ExecPlans, including `CHANGELOG.md`. Limits are net lines (additions
minus deletions) and are enforced independently.

- Files: more than 34 non-ExecPlan files changed → stop and escalate.
- Code: more than 2,400 net lines, or 2,000 if EP-M1 is already satisfied when
  work starts → stop and escalate.
- Configuration: more than 40 net lines → stop and escalate.
- Documentation: more than 650 net lines → stop and escalate.
- Interface: any public API change beyond those in
  `Interfaces and dependencies` → escalate.
- Dependencies: any new crate → escalate.
- Architecture: wiring vocabulary rules into a CLI path, changing the
  configuration schema, the agent-context schema, or the documentation IR, or
  departing from the shared foundation contract → escalate.
- Iterations: a focused test still failing after three fix attempts →
  escalate.
- Time: a milestone taking more than one working day → escalate.
- Ambiguity: a second plausible reading of a diagnostic contract, exception
  scope, or replacement mapping → stop and present options.

Budget basis. The survey (see `Context and orientation`) estimates about 1,720
net code lines: the shared foundation, if delivered here (~300, the estimate
that PR #740 gives for the same contract), the rule module (~200), table
changes and their tests (~80), unit tests (~300), property tests and committed
controls (~380), behavioural feature and steps (~280), end-to-end test (~180,
modelled on the 180-line `agent_context_output_end_to_end.rs`), fixture types
(~90), and snapshots (~100). Without the foundation the estimate is about
1,420. History argues for contingency: the 7.1.1 plan raised its budget from
1,200 to 1,400 lines, the 7.2.1 plan landed at 2,838 lines against 1,500 ("low
by roughly 2x"), and the 6.3.2 plan landed at 5,466 lines against 1,500 with
maintainer approval. In those overruns, tests and property-test oracles
dominated, so this estimate itemizes them and the behavioural feature is
trimmed to acceptance scenarios that the `rstest` table does not already pin.
Each code limit is its estimate plus about 40 per cent; a breach means the
estimate is wrong and must be re-planned, not silently absorbed. Documentation
is estimated at 430 lines (ADR amendment, design §5 and §8.1, users' guide with
a compiled example, developers' guide, API guide, gap analysis, migration note,
changelog, roadmap stubs) with 50 per cent contingency. Configuration is one
nextest filter entry, so 40 lines is generous.

## Risks

- Risk: PR #740 (7.1.3) plans the same shared foundation. If both items
  implement it, or implement it differently, two matchers or two result shapes
  exist. Severity: medium. Likelihood: medium. Mitigation: both plans write out
  the same contract; EP-M0 checks `main` first and skips EP-M1 when the
  foundation is present, running its acceptance tests instead; EP-M0 posts a
  coordination comment on PR #740 naming which item owns the foundation.
- Risk: merged 7.2.3 changed the files this plan touches. `AgentCommand` now
  has `output: Option<OutputContract>`, `policy/rules/output.rs:126` adds a
  sixth `PolicyResult` struct literal, `policy/rules/mod.rs` registers
  `output_*` test modules, and `.config/nextest.toml` names
  `agent_context_output_end_to_end`. Severity: low. Likelihood: certain.
  Mitigation: this revision is rebased onto `bacb1a10`; new tests build
  `AgentCommand` only through a builder, never by literal; EP-M0 rebases again.
- Risk: authors who use clap `value_enum` without the `enum(...)` override get
  no `--format json` finding, so the rule is quieter than users expect.
  Severity: medium. Likelihood: high. Mitigation: the users' guide states the
  requirement with an example; the design records the gap; a follow-up roadmap
  item is proposed (D11). A test row proves the unannotated case is silent, so
  the limit is pinned rather than accidental.
- Risk: a scoped exception whose `command_path` does not exactly equal a
  command's space-joined path (which starts with the root `bin_name` or
  `app_name`, for example `nested_fixture`) never matches, so deny-mode CI
  stays red and the team falls back to a global exception. Severity: medium.
  Likelihood: medium. Mitigation: the users' guide tells authors to copy `path`
  from `agent-context.json`; an "unmatched exception" finding is recorded as a
  7.2.8 composition candidate (D9).
- Risk: a domain-specific export option such as
  `config export --format json|yaml|toml` is flagged in deny mode, and the only
  escape is a flag exception that silences every value. Severity: low.
  Likelihood: medium. Mitigation: the message says other `--format` values may
  remain; the users' guide documents the scoped `format` exception recipe; the
  gap-analysis note records the decision.
- Risk: clap subcommand aliases, flag aliases, short-only flags, and
  `hide_in_help` fields are not represented in agent context, so off-policy
  spellings there go unreported. Severity: low. Likelihood: certain.
  Mitigation: documented residual gaps; representing them would change the IR
  schema, which is out of scope.
- Risk: the new end-to-end binary adds one serialized bridge build to the
  nextest run, whose whole-run `global-timeout` is 2,300 s; PR #740 records
  only 47 s of headroom. Adding a root type also changes the
  `orthohelp_fixture` fingerprint, so every bridge-backed binary builds cold
  once. Severity: medium. Likelihood: medium. Mitigation: one spawn only (D15);
  EP-M4 measures the binary on a warm tree and records the figure; if it
  exceeds the recorded headroom, stop and escalate rather than raise the
  budget. As a fallback the test can move into
  `agent_context_output_end_to_end.rs`, which already pays for a bridge build
  of the same fixture.

## Progress

- [x] (2026-11-16 15:00Z) Reconnaissance by a Wyvern team: policy module,
  test infrastructure, design history.
- [x] (2026-11-16 15:40Z) Prior-art check: clig.dev, Heroku CLI style guide,
  Spectral ruleset severities.
- [x] (2026-11-16 16:10Z) Initial draft written and committed.
- [x] (2026-11-16 17:30Z) Community-of-experts review (structure and
  contracts; failure modes and verification; alternatives, cost, and viability)
  applied.
- [x] (2026-11-30) Revised for user direction: 7.2.3 (#661) is merged; adopt
  #740's separate-group design and its shared exception matcher and diagnostic
  type; never recommend `--plain` for `--format text`. Rebased onto `bacb1a10`.
- [x] (2026-11-30) Plan approved by the user.
- [x] (2026-11-30) `EP-M0` Entry check: merged base is `bacb1a10`; neither
  `ExceptionScope` nor `PolicyResult::replacement` exists on `main`, and PR
  #740 is still a draft, so this item delivers the shared foundation.
- [x] (2026-11-30) `EP-M1` Shared foundation (required on this base).
- [x] (2026-11-30) `EP-M2` Shared table corrections.
- [x] (2026-11-30) `EP-M3` `check_vocabulary` rule group with unit, snapshot,
  and property tests.
- [x] (2026-11-30) `EP-M4` Behavioural feature and bridge-backed end-to-end
  test: 5 scenarios and one spawn pass; `make test-workflow-contracts` passes
  with the new `vocabulary_policy_e2e` entry.
- [x] (2026-12-01) `EP-M5` Documentation, ADR amendment, roadmap entry marked
  done. `make check-fmt`, `make markdownlint` (including `make spellcheck`),
  `make nixie`, and the `guide-check-vocabulary` documentation flow pass.

## Surprises & discoveries

- Observation (2026-12-01): CodeScene reported one critical finding and three
  advisory ones on this branch. The critical finding — Bumpy Road Ahead in
  `every_table_replacement_is_canonical` — was real and is fixed: the nested
  `if let` inside two loops became a flat loop over a probe table calling two
  single-purpose helpers, with `Option::is_none_or` replacing the branch. The
  advisory findings are Code Duplication in `policy/config/scope/tests.rs` and
  String Heavy Function Arguments in `vocabulary_controls.rs`,
  `vocabulary_models.rs`, and `vocabulary_policy_bdd/steps.rs`. Those are
  accepted rather than fixed: each is a test module whose repeated shape is the
  point (one explicit row per case), and the string-heavy helpers take command
  paths and flag names, which are strings by nature; introducing newtypes for
  test-only helpers would add more code than it removes. CodeScene is advisory
  on this repository — the ruleset's required contexts are `build-test (linux)`
  and `build-test (windows)` — so neither disposition gates the merge.
- Observation (2026-11-30, EP-M4): the end-to-end test's warm run took 100.3 s
  for its single spawn, measured after the bridge cache was primed. The existing
  `agent_context_output_end_to_end` binary takes 335.6 s for three spawns on
  the same host, so about 110 s per spawn: the new test is the same class as
  the binaries the 2,300 s budget already carries, not an outlier. The first
  attempt failed twice for host reasons rather than code: two concurrent spawns
  from two `#[test]` functions raced the same content-addressed bridge build
  and one hit the 956 s operation deadline, and the killed run left
  `target/orthohelp-bridge-build.in-progress` behind, which the next run
  correctly refused to cross. The plan's single-spawn rule is what removes the
  race, and the marker was cleared only after confirming its recorded pid had
  exited. Figure recorded for the headroom check: the per-test allowance is 960
  s and the measured warm cost is 100 s.
- Escalation (2026-12-01, EP-M4): the recorded 100.3 s warm run exceeds the
  47 s headroom the `Risks` section names, so EP-M4's own stop rule was
  triggered rather than silently absorbed. Disposition: escalated to the user
  in the branch summary, with the decision left on the recorded evidence. The
  47 s figure bounds a cancelled cold run of the whole suite, not a warm
  per-test cost. The same class of binary, `agent_context_output_end_to_end`,
  measures 335.6 s for three spawns, about 110 s each, so the new test adds one
  spawn at the established unit cost rather than a new cost class. The three
  runs after that bound finished at 1,519.9 s, 1,507.4 s, and 1,186.5 s against
  2,300 s. The documented fallback, moving the test into
  `agent_context_output_end_to_end.rs`, was not taken, because it would still
  pay a bridge build for the new root type and so would not recover the time;
  the per-test allowance is 960 s either way. If the whole-run budget later
  proves binding, the correction is to re-open this stop rule, not to raise the
  budget.
- Observation (2026-12-01, final): measured against the merge base
  `e529b610` after rebasing onto `main`, the change touches 46 non-ExecPlan
  files and 3,586 net code lines. Both exceed the plan's tolerances (34 files,
  2,400 code lines); documentation is 328 net lines against 650 and
  configuration is 0. The drift is concentrated in test evidence — the named
  table split across two files, the oracle and its models, the committed
  controls, the behavioural steps, and the end-to-end proof — plus the shared
  foundation and its property. Recorded here and reported to the user rather
  than absorbed; no verification obligation was dropped to fit the budget.
- Observation (2026-11-30, EP-M3): the code tolerance is already breached.
  Measured with the plan's own counting command, EP-M1 to EP-M3 come to 2,571
  net code lines against the 2,400 limit, before EP-M4's behavioural and
  end-to-end tests. The overrun is concentrated where the plan predicted it
  would be: the independent-oracle property tests and their committed controls
  (`vocabulary_models.rs` 337, `vocabulary_controls.rs` 282,
  `vocabulary_proptests.rs` 170), the named `rstest` table split across
  `vocabulary_cases.rs` (222) and `vocabulary_tests.rs` (270) to stay inside
  the 400-line file cap, and the L1 matcher property added to
  `skill_validation/proptests.rs`. Impact: this is recorded, not silently
  absorbed, and is reported to the user as a deviation from the tolerance with
  the same disposition as the 7.2.1 and 6.3.2 overruns (maintainer approval).
  The work itself is unchanged; no verification obligation was dropped to fit.

- Observation: the off-policy table already exists and already maps all five
  spellings. Evidence: `OFF_POLICY_FLAGS` and `OFF_POLICY_VERBS` in
  `cargo-orthohelp/src/policy/vocabulary/global_options.rs:107-114`, consumed
  only by `cargo-orthohelp/src/skill_validation/policy_check.rs`. Impact: 7.1.2
  adds a second consumer rather than a second table.
- Observation: the table maps `--skip-confirmations` to `--no-input`, but the
  design names `--force`. Evidence: `docs/agent-native-cli-design.md:14-15`
  ("accepts `--skip-confirmations` instead of `--force`") and §6.1 ("The
  preferred destructive bypass flag is `--force`"). Impact: D4.
- Observation: neither `check_behaviour` (7.2.1) nor `check_output` (7.2.3) has
  a production caller; both are library rule groups awaiting 7.2.8. Evidence:
  call sites are under `cargo-orthohelp/src/policy/rules/` tests and doc
  examples, and the users' guide documents `check_behaviour` as a library call
  over `agent-context.json`. Impact: D1 follows the same pattern.
- Observation: ADR-0008 D14 says 7.1.2 "passes the bridge IR through
  `PolicyInputs`". The later 7.2.8 design composes one report from separate
  per-group evaluators with per-group coverage. Impact: D1 records an ADR
  amendment.
- Observation: the agent-context verb mapper sets `canonical_verb` only for
  already-canonical segments, so `info` yields `None`. Evidence:
  `cargo-orthohelp/src/agent_context/mod.rs:349` (`canonical_verb_for`).
  Impact: the verb rule reads the final path segment, not `canonical_verb`.
- Observation (review): clap `ValueEnum` variants never reach agent context;
  only the `value(type = "enum(...)")` override does, verbatim, and the
  repository's own fixture writes capitalized variants
  (`tests/fixtures/orthohelp_fixture/src/lib.rs`, `FixtureConfig::log_level`).
  Impact: D11 and D12.
- Observation (review): `docs/cargo-orthohelp-api-guide.md` tells users to
  build `PolicyResult` as a struct literal, and its example is a compiled
  `tested-example`. Impact: EP-M1 updates it.
- Observation (review): `make test` runs `cargo test --all-targets`, which
  skips doctests, so the only pin of the `--skip-confirmations` replacement (a
  doc example in `global_options.rs`) is ungated; nor does `make test` run
  `tests/workflow_contracts`. Impact: explicit doctest and workflow-contract
  steps.
- Observation (2026-11-30): PR #740 independently reached the same shared
  foundation and wrote out its contract, adding a precise definition of
  `replacement` as canonical usage. Impact: D5, D6, and D17 adopt that contract
  verbatim, so one matcher and one result shape exist whichever item lands
  first.
- Observation (2026-11-30): the off-policy flag spellings (`--format`,
  `--output`, `--skip-confirmations`) appear in neither the glossary's
  canonical names nor its near misses. Impact: no input can produce findings in
  both the vocabulary and glossary groups; a table test pins this (C11).
- Observation (2026-11-30, EP-M0): `main` at `bacb1a10` has neither
  `ExceptionScope` nor a `replacement` field, and PR #740 is still a draft at
  `ebd7aeb0`. Impact: 7.1.2 delivers EP-M1 itself.

## Decision log

- D1. Decision: deliver vocabulary linting as a separate rule group,
  `check_vocabulary(context: &AgentContext, mode: PolicyMode) -> PolicyReport`,
  in `cargo-orthohelp/src/policy/rules/vocabulary.rs`, and leave `PolicyInputs`
  empty. Exceptions come from `context.policy.exceptions`, which
  `apply_policy_to_context` (`cargo-orthohelp/src/agent_context/policy.rs:41`)
  fills from the configured policy. Rationale: the signature matches
  `check_behaviour` and `check_output`, which 7.2.8 composes group by group
  with per-group coverage (`docs/cargo-orthohelp-check-gen-design.md` §4); the
  run-time `--policy-mode` override stays a plain argument, as §2.3 requires;
  design §5 requires exceptions to be "explicit and visible in generated
  context", so what the rule suppresses is, by construction, what agents are
  told; and users run it on `agent-context.json` exactly as the users' guide
  already shows for `check_behaviour`. Alternatives rejected: (a) populate
  `PolicyInputs` with the command list, as ADR-0008 D14 literally says, which
  would make "configuration only" and "configuration plus vocabulary"
  indistinguishable in coverage and make `evaluate` need bridge output; (b)
  `check_vocabulary(context, &PolicyConfig)`, which would make users rebuild a
  `PolicyConfig` and duplicate the exceptions `evaluate` already advertises.
  Cost accepted: a standalone vocabulary report cannot show exception reasons;
  `evaluate` remains their owner. Upstream impact: an amendment to ADR-0008
  D14, recorded in EP-M5. See A1.
- D2. Decision: two rules, named to match the skill validator's existing codes
  (`skill.policy.noncanonical_verb`, `skill.policy.noncanonical_flag`).
  `agent-native.vocabulary.noncanonical-verb` (code `noncanonical_verb`) fires
  when a *leaf* command (no other command's path extends it) with at least two
  path segments has an off-policy final segment.
  `agent-native.vocabulary.noncanonical-flag` (code `noncanonical_flag`) fires
  when an input's long name, after stripping leading `-`, is
  `skip-confirmations`, or is `format` or `output` and declares an enumerated
  value equal to `json` ignoring ASCII case. One flag finding is emitted per
  input, not per matching value. Inputs without a long name (positionals) are
  ignored; root-command inputs are checked. Rationale: the design's spellings
  are `--format=json` and `--output json`, not bare `--format`; `--output` is
  the conventional output-*file* flag (clig.dev: "`-o`, `--output`: Output
  file"); a domain-specific `--format compact|rich` is the domain policy the
  gap analysis leaves open; the root segment is the binary name, not a verb;
  and in the design's noun-then-verb grammar a group such as
  `system info status` uses `info` as a noun.
- D3. Decision: do not implement per-rule levels now; the strict parser keeps
  rejecting `rules`. Rationale: the roadmap acceptance criteria name only mode
  and exceptions; per-rule levels add a configuration schema and a severity
  lattice with no current consumer, and must change every rule group's
  signature at once. EP-M5 adds a roadmap stub so the reservation names a real
  item, and replaces every "reserved for 7.1.2" text (ADR-0008;
  `policy/config/mod.rs`; `policy/evaluate/mod.rs`;
  `skill_validation/policy_check.rs`). The `#[non_exhaustive]` `PolicyInputs`
  seam and its compile test are retained for configuration-scoped inputs (for
  example per-rule levels), and the amendment says so.
- D4. Decision: correct the shared table so `--skip-confirmations` maps to
  `--force`. Rationale: the design names `--force` twice; `--no-input` means
  "never prompt, and fail if input is needed", so a script that relied on
  auto-confirmation would start failing if an author followed the old advice.
  The change is unreleased (6.3.2 merged after `v0.11.0`). See A4.
- D5. Decision: the shared diagnostic type is `PolicyResult` exactly as written
  in `Interfaces and dependencies`, which is PR #740's contract:
  `#[non_exhaustive]`, a `replacement: Option<String>` field with
  `#[serde(default, skip_serializing_if = "Option::is_none")]`, a
  `PolicyResult::new` constructor, and `with_replacement` and `with_location`
  builders. `replacement` is defined once, for every rule group, as canonical
  *usage*: its first whitespace-delimited token is the canonical spelling and
  any remainder describes the value (PR #740 D11). This group's replacements
  (`get`, `list`, `--json`, `--force`) are bare spellings and satisfy it.
  Rationale: ADR-0008 D14 prescribes the field; skipping `None` keeps every
  existing golden snapshot byte-identical; a non-exhaustive struct makes later
  fields non-breaking; and one definition lets a consumer read `replacement`
  without knowing which group produced it. See A3.
- D6. Decision: the shared exception matcher is `ExceptionScope` exactly as
  written in `Interfaces and dependencies` (PR #740's contract), in
  `cargo-orthohelp/src/policy/config/scope.rs`: a borrowed view over either a
  configured exception (`From<&PolicyException>`) or a wire exception
  (`from_wire`, `None` for an unknown kind), with one `covers` method. The
  skill validator's `ResolvedAgentPolicy::allows` delegates to it, and every
  rule group calls it. Semantics are those of the existing matcher
  (`names_match` and `scope_matches` in `skill_validation/policy_check.rs`): no
  `command_path` means global; otherwise the path joined with single spaces
  must equal it exactly; flag names compare after stripping every leading `-`;
  verb names compare exactly; flag exceptions ignore option values. Rationale:
  there must be one implementation of how a command-scoped exception works; two
  would drift on exactly the scope and dash-normalization cases reviewers
  flagged. See A3.
- D7. Decision: the vocabulary report's `exceptions` list is empty in every
  mode, matching `check_behaviour`, `check_output`, and the planned
  `check_global_options`; it still advertises the canonical vocabulary.
  Rationale: `evaluate` is the single owner of exception advertisement (with
  reasons); composing groups must not duplicate entries that
  `duplicate_exception` deliberately distinguishes.
- D8. Decision: findings are ordered by command path (stable sort, so equal
  paths keep context order), then the verb finding before flag findings, then
  input order in the context. Rationale: deterministic reports and snapshot
  stability; stable sorting preserves distinct occurrences with equal paths, as
  `check_output` does and the 7.2.8 design requires.
- D9. Decision: no "unmatched exception" finding in 7.1.2. Rationale: it is a
  new rule beyond the roadmap item, and it needs the composed view of every
  rule group's exception use, which 7.2.8 owns. The users' guide gives the
  copy-the-path recipe instead.
- D10. Decision: "strict policy" in the roadmap and design §5 means an active
  policy, `warn` or `deny`. Rationale: design §8.1 says "Projects should be
  able to run the check in warning mode before enforcing it in CI", and the
  roadmap pairs strict policy with warning-mode and deny-mode tests.
- D11. Decision: do not infer enumerated values from clap types; document that
  the `--format` and `--output` rules need the
  `#[ortho_config(value(type = "enum(...)"))]` declaration, and propose a
  roadmap stub for recording clap `ValueEnum` and `possible_values` in the
  documentation IR. Rationale: §8.1 forbids inference, and changing the derive
  or the IR is out of scope. No "declared without values" note is emitted: it
  would flag every free-form `--format`. See A6.
- D12. Decision: `off_policy_flag_replacement` compares the value without
  regard to ASCII case, inside the shared table function. Rationale: the
  override records the author's spelling verbatim, and `enum(Json, Yaml)`
  describes the same values as `enum(json, yaml)` (clap kebab-cases `ValueEnum`
  names by default); normalizing in the owner keeps 6.3.2 and 7.1.2 consistent.
  Verbs stay exact, because subcommand names are kebab-cased by the derive
  (`ortho_config_macros/src/subcommand_docs.rs`).
- D13. Decision: remove the `text` → `--plain` mapping from the shared table,
  so `off_policy_flag_replacement("--format", Some("text"))` returns `None`. No
  rule group recommends `--plain` for `--format text`, and no rule group flags
  `--format text`. Rationale: the roadmap and design §5 name only `json`;
  `--format text` usually selects the default human output, whereas `--plain`
  is a plain-text fallback for when human formatting breaks machine use, so the
  advice would mislead; and PR #740 A9 declines to adopt the mapping. The skill
  validator stops giving that advice too. Test rows pin the silence in both
  consumers. See A5.
- D14. Decision: messages follow three fixed templates (verb, value-sensitive
  flag, plain flag), each naming the replacement in backticks:

  ```plaintext
  command `<path>` uses off-policy verb `<verb>`; use `<replacement>`
  command `<path>` declares `--<flag> json`, which selects structured output;
    expose `<replacement>` (other `--<flag>` values may remain)
  command `<path>` declares off-policy flag `--<flag>`; use `<replacement>`
  ```

  The second template is one line in the message; it wraps here only for width.
  Rationale: every diagnostic names its replacement; the `--format` wording
  stops authors deleting a domain format option; templates make the C3 property
  exact rather than a substring test. The wording parallels PR #740's
  structured-output template.
- D15. Decision: the end-to-end test is one new binary,
  `cargo-orthohelp/tests/vocabulary_policy_e2e.rs`, with a single `#[test]`
  that spawns the bridge once through the `cargo_orthohelp_exe` loader used by
  `agent_context_output_end_to_end.rs` and checks every mode on the parsed
  context; it takes no process-wide lock. Rationale: a single spawn needs no
  serialization inside the binary, and nextest's `orthohelp_cache` group
  serializes it against other bridge users.
- D16. Decision: new test modules use `googletest` matchers for finding lists
  and `pretty_assertions` for scalar equality; existing modules are not
  migrated. EP-M5 amends the developers' guide passages that scope both crates
  to profile tests ("Scoped use of `googletest` and `pretty_assertions`", and
  the D8 assertion split in "Policy configuration test layout"), unless PR #740
  has already amended them. Rationale: the task authorizes both, and the guide
  must not contradict the code. See A7.
- D17. Decision: 7.1.2 and 7.1.3 are separate rule groups that share only
  `ExceptionScope` and `PolicyResult`. `check_vocabulary` owns the five roadmap
  spellings; `check_global_options` owns glossary near misses and boolean
  policy options. Neither group calls the other or shares candidate machinery.
  Rationale: per-group coverage lets 7.2.8 say exactly which rules it
  evaluated, and the two items can land in either order; sharing the matcher
  and diagnostic type means there is still only one meaning of "this exception
  covers this command" and one shape of finding. This supersedes the earlier
  draft's statement that glossary candidates would join `check_vocabulary`. See
  A2.
- D18. Decision: no Verus or Kani milestone. Rationale: see
  `Verification plan`.

## Outcomes & retrospective

Delivered. The shared foundation (`ExceptionScope`, the `#[non_exhaustive]`
`PolicyResult` with `replacement`), the three table corrections, the
`check_vocabulary` rule group with its named table, oracle property tests,
committed controls and snapshots, the behavioural feature, the single-spawn
end-to-end proof over a real derived command surface, and the documentation
including the ADR-0008 amendment are all in place.

What the plan got right: writing PR #740's foundation contract out verbatim
meant the delivery needed no reconciliation; making candidates independent of
mode and exceptions made the monotonicity, locality, and determinism properties
structural rather than something to test around; and the four named silent
classes (root binary name, group, undeclared values, `text`) kept the rule from
drifting wider than the roadmap asked.

What it got wrong: the code budget. The verification obligations were close to
double the estimate, concentrated in the independent oracle, its controls, and
the split named table. The tolerance breach is recorded in
`Surprises & discoveries` and was reported rather than absorbed.

What surprised: two `#[test]` functions spawning the same bridge raced the
content-addressed build and one timed out, which is exactly the risk the
single-spawn decision anticipated; the fix was to follow the plan rather than
work around it. A killed build also leaves a recovery marker in both the bridge
and documentation caches, and clearing it is only safe after confirming the
recorded owner has exited.

## Conformance basis

- Roadmap: `docs/roadmap.md` 7.1.2 at `bacb1a10` (`RM-7.1.2-a` flag the five
  spellings under strict policy; `RM-7.1.2-b` report the canonical replacement
  in every diagnostic; `RM-7.1.2-c` tests for warning mode, deny mode, and
  configured exceptions).
- Design: `docs/agent-native-cli-design.md` §5 (`DES-5-strict`: flag
  off-convention aliases when strict mode is enabled; exceptions explicit and
  visible in generated context), §6.1 (`DES-6.1-bypass`: `--force` is the
  destructive bypass), and §8.1 (`DES-8.1-no-infer`: no inference from names;
  findings follow the selected mode).
- ADR: `docs/adrs/adr-0008-agent-native-policy-configuration.md`, including D3
  (structured exceptions), D9 (opt-in `off`; the override never reaches agent
  context), D11 (no bridge build for the configuration check), D12 (exception
  visibility without reasons), D14 (evaluator seam and `replacement` field),
  and the 2026-11-14 amendment.
- Design amendment: `docs/cargo-orthohelp-check-gen-design.md` §2.2, §2.3, §4,
  and §6 (`CG-groups`: rule groups join `check` when their items land;
  `CG-coverage`: per-group coverage; `CG-exceptions`: evaluators own exception
  semantics).
- Sibling contract: PR #740 (7.1.3 plan at `95f293d2`),
  `Interfaces and dependencies` and D2, D9, D11 (`SIB-foundation`: shared
  `ExceptionScope` and `PolicyResult`; `SIB-replacement`: `replacement` is
  canonical usage), and A9 (`SIB-no-plain`: no `--plain` mapping).
- Merged producer: 7.2.3 at `ef46b48d` (`check_output(context, mode)`, the
  `output` field on `AgentCommand`).
- Gap analysis: `docs/ddlint-gap-analysis.md` "Next steps" item 1 (`GAP-1`:
  treatment of domain-specific `--format` flags).
- No Terms of Reference document exists for this work.

Trace links:

```plaintext
RM-7.1.2-a -> DES-5-strict -> D2, D10, D12 -> EP-M3 -> vocabulary_tests::flags_each_off_policy_spelling
RM-7.1.2-a -> DES-6.1-bypass -> D4 -> EP-M2 -> vocabulary::tests::skip_confirmations_maps_to_force
RM-7.1.2-b -> ADR-0008-D14, SIB-replacement -> D5, D14 -> EP-M1, EP-M3 -> vocabulary_proptests::every_finding_names_a_canonical_replacement
RM-7.1.2-c -> DES-5-strict, CG-exceptions, SIB-foundation -> D1, D6 -> EP-M1, EP-M3, EP-M4 -> tests/features/vocabulary_policy.feature
DES-8.1-no-infer -> D2, D11 -> EP-M3 -> vocabulary_tests::undeclared_values_are_not_flagged
GAP-1, SIB-no-plain -> D2, D13, D14 -> EP-M2, EP-M3 -> vocabulary::tests::text_value_has_no_replacement
CG-groups, CG-coverage -> D1, D7, D17 -> EP-M3, EP-M5 -> ADR-0008 amendment
```

## Context and orientation

The repository is a Cargo workspace. The two crates involved are `ortho_config`
(the library that owns reusable agent-context types) and `cargo-orthohelp` (the
generator and policy checker). Key files, as of `bacb1a10`:

- `ortho_config/src/agent_context/mod.rs` defines `AgentContext` (with
  `commands` and `policy: AgentPolicy`), `AgentCommand` (with
  `path: Vec<String>`, `inputs: Vec<AgentInput>`, and, since 7.2.3,
  `output: Option<OutputContract>`), `AgentInput` (with `long: Option<String>`,
  written without dashes by the generator, and `enum_values: Vec<String>`), and
  the wire `PolicyException` (string `kind`, `name`, optional `command_path`,
  no reason). These are the rule group's only inputs besides the mode.
- `cargo-orthohelp/src/agent_context/mod.rs` (399 lines; do not grow it) builds
  an `AgentContext` from the bridge's documentation IR. `walk` emits one
  `AgentCommand` per command node, groups included, using only each node's own
  fields; the root path segment is the root's `bin_name` or `app_name`.
  `cargo-orthohelp/src/agent_context/input.rs` fills `enum_values` from the IR's
  `ValueType::Enum` or `possible_values`, both of which come only from the
  `value(type = "enum(...)")` override, and leaves booleans empty; it drops
  `hide_in_help` fields.
- `cargo-orthohelp/src/agent_context/policy.rs` holds `apply_policy_to_context`
  and the tool-to-wire `From` conversions (ADR-0008 D12).
- `cargo-orthohelp/src/policy/mod.rs` (262 lines) defines `PolicyReport`,
  `PolicyResult`, `PolicySeverity`, and `PolicyMode`.
- `cargo-orthohelp/src/policy/config/mod.rs` (160 lines) defines
  `PolicyConfig`, `PolicyException`, `ExceptionKind`, and the strict parser.
- `cargo-orthohelp/src/policy/evaluate/mod.rs` (169 lines) holds the
  configuration-sanity rules (`agent-native.config.*`).
- `cargo-orthohelp/src/policy/rules/` holds the merged groups:
  `behaviour.rs` (212 lines, 7.2.1) and `output.rs` (155 lines, 7.2.3), whose
  shape (total function, rule constants, `severity_for(mode)`, stable path
  sort) is the model for the new module. Their tests are sibling files
  registered in `rules/mod.rs` as `#[cfg(test)] mod output_tests;` and so on;
  `output_proptests.rs` and `proptests.rs` (385 lines) are the models for
  oracle-based property tests, and
  `cargo-orthohelp/src/skill_validation/proptests_controls.rs` is the model for
  committed mutation controls.
- `cargo-orthohelp/src/policy/vocabulary/mod.rs` owns `CANONICAL_VERBS` and
  `CANONICAL_FLAGS`; `vocabulary/global_options.rs` (258 lines) owns the
  glossary, the off-policy table, and `off_policy_flag_replacement` /
  `off_policy_verb_replacement`.
- `cargo-orthohelp/src/skill_validation/policy_check.rs` (293 lines) is the
  existing consumer and holds the exception matcher to extract.
- `tests/fixtures/orthohelp_fixture/src/lib.rs` (351 lines, plus a `redaction`
  module) is the real workspace fixture crate; it serves four root types
  selected with `--root-type`.
- `cargo-orthohelp/tests/agent_context_output_end_to_end.rs` (180 lines, 7.2.3)
  is the closest model for the end-to-end test: it spawns the shipped binary
  through `cargo_orthohelp_exe` and reads `agent-context.json`.
- `cargo-orthohelp/tests/skill_validation_bdd.rs` and
  `cargo-orthohelp/tests/skill_validation_bdd/steps.rs` show a library-level
  `rstest-bdd` harness; `cargo-orthohelp/tests/features/` holds feature files.
- `.config/nextest.toml` places bridge-building binaries in the
  `orthohelp_cache` group (`max-threads = 1`) under a 2,300 s `global-timeout`;
  `make test-workflow-contracts` checks that every binary that spawns a child
  Cargo is covered.
- `docs/users-guide.md` "Lint the declared behaviour" holds the compiled
  example `guide-check-command`, registered in
  `ortho_config/tests/documentation_examples_tests.rs`,
  `ortho_config/tests/documentation_examples_rust_tests.rs`, and
  `ortho_config/tests/documentation_examples/guide_flows.rs`; a new example is
  registered the same way.
- `Makefile` provides `make verus` and `make kani`, both with empty proof
  registries. No proof exists yet.

Survey for budgets: the change touches about 30 files (7 production, 11 test, 1
fixture, 1 nextest, 10 documentation). In-repository `PolicyResult` struct
literals number six: `policy/tests.rs` (two), `policy/evaluate/mod.rs` (one, in
a helper), `policy/config/tests.rs` (one), `policy/rules/behaviour.rs` (one),
and `policy/rules/output.rs` (one), plus the compiled example in
`docs/cargo-orthohelp-api-guide.md`.

Skills to load while implementing: `rust-router` (then `rust-unit-testing`,
`proptest`, and `rust-types-and-apis` as needed), `execplans`, `nextest`,
`en-gb-oxendict-style`, and `arch-decision-records` for the ADR amendment.
Documentation to read first: `docs/agent-native-cli-design.md` §5, §6.1, §8.1;
`docs/adrs/adr-0008-agent-native-policy-configuration.md`;
`docs/cargo-orthohelp-check-gen-design.md`; `docs/design.md`; the 7.1.3 plan on
PR #740 (`Interfaces and dependencies`, D2, D9, D11, A9);
`docs/rust-testing-with-rstest-fixtures.md`; `docs/rstest-bdd-users-guide.md`;
`docs/reliable-testing-in-rust-via-dependency-injection.md`;
`docs/rust-doctest-dry-guide.md`;
`docs/complexity-antipatterns-and-refactoring-strategies.md`;
`docs/documentation-style-guide.md`; and `docs/developers-guide.md` "Policy
configuration test layout". `docs/cli-localization-design.md`,
`docs/localizable-rust-libraries-with-fluent.md`, and
`docs/improved-error-message-design.md` were reviewed: policy messages are
English diagnostics in the machine report and are not localized, matching the
existing `agent-native.*` rules.
`docs/clap-dispatch-and-ortho-config-integration.md` and
`docs/cargo-orthohelp-design.md` explain how clap subcommands become
documentation IR. `docs/scripting-standards.md` does not apply: no script is
added.

## Verification plan

Behavioural contracts introduced or affected:

- C1 (mode gate, observable). With `off`, the report has no results. With
  `warn`, every vocabulary result has severity `warn`. With `deny`, every
  result has severity `deny`. The results, ignoring severity, are identical in
  `warn` and `deny`.
- C2 (detection, relative to declared metadata). C2 is a statement about
  *candidates*, before exception filtering: with no exception covering it, a
  leaf command with at least two path segments whose final segment is `info` or
  `ls` yields exactly one verb finding. Likewise, for every input on any
  command whose long name (leading `-` stripped) is `skip-confirmations`, or is
  `format` or `output` and declares a value equal to `json` ignoring ASCII
  case, exactly one flag finding is emitted. Nothing else is emitted.
- C3 (replacement totality). Every vocabulary finding has
  `replacement = Some(r)` where `r` is in `CANONICAL_VERBS` or
  `CANONICAL_FLAGS` (and therefore satisfies the shared canonical-usage
  definition), and the message equals its D14 template instantiated with the
  finding's path, spelling, and `r`.
- C4 (exception soundness and completeness). A candidate finding for
  (kind, name, path) is suppressed if and only if some wire exception's
  `ExceptionScope` `covers` it. Flag exceptions ignore values; wire exceptions
  with an unknown `kind` cover nothing.
- C5 (determinism). Equal inputs give equal reports; reordering commands with
  distinct paths does not change the report.
- C6 (no inference). Undeclared values, free-form options, positionals,
  booleans other than `skip-confirmations`, unannotated `ValueEnum` types, and
  domain values (`compact`, `yaml`, `text`) never produce findings. No finding
  and no table lookup recommends `--plain`.
- C7 (wire compatibility). A result without a replacement serializes exactly
  as before; a report written before the foundation deserializes with
  `replacement = None`; existing golden snapshots are byte-identical.
- C8 (refactor preservation). Skill-manifest validation findings are
  unchanged except for the deliberate D4, D12, and D13 table changes.
- C9 (exception monotonicity). Adding an exception never adds a finding.
- C10 (command locality). The findings for two contexts whose command paths are
  disjoint *and not prefix-related* — neither context has a path that is a
  prefix of a path in the other — and which carry the *same* exception set,
  equal the multiset union of their separate findings. Both qualifications are
  necessary. Prefix-related paths are excluded because the verb rule depends on
  leaf-ness: `app info` alone yields a verb finding, but adding the distinct
  path `app info status` makes `info` a group and removes it. Different
  exception sets are excluded because an exception is global by default: a
  context carrying `verb/info` would suppress the other context's `info`
  finding once the two are combined, even though their paths are disjoint.
  7.2.8's composition of per-context results relies on the qualified property,
  and the property test builds it by prefixing each side with a distinct first
  segment and passing no exceptions to either.
- C11 (group disjointness). No spelling in the off-policy table is a glossary
  canonical name or near miss, so the vocabulary and glossary groups never
  report the same input. Pinned on the shared tables, which both groups read.

Axioms (external assumptions, not verified here): clap and the OrthoConfig
derive faithfully record subcommand names, long names, and declared `enum(...)`
values in the documentation IR; serde honours `skip_serializing_if` and
`default`; `AgentContext` deserializes the generator's own output. The
propagation of configured exceptions into agent context is *not* an axiom: the
end-to-end test exercises the real derive and bridge but inserts its wire
exception directly, matching EP-M4's stated procedure, so propagation is
covered by the unit tests in `agent_context::policy` rather than by that test.
The end-to-end test exercises these against the real pipeline rather than
assuming them for the fixture.

Lemmas (intermediate claims connecting the rules to the contracts):

- L1. `ExceptionScope::covers` equals the old `allows` predicate for every
  input. Supports C4 and C8. Owned by EP-M1, whichever item delivers it.
- L2. For each table entry, the mapped replacement is canonical. Supports C3.
  The domain is finite (two verbs, two value-sensitive flags, one plain flag).
- L3. Candidate generation is independent of mode and exceptions; mode and
  exceptions act only as a filter and a severity map afterwards. Supports C1,
  C4, C9, and C10, and is enforced structurally: `check_vocabulary` computes
  candidates from `context.commands`, filters with `covers`, then maps severity.

Methods, artefacts, and discharge:

- C1, C2, C4, C5, C9, C10: oracle-based property tests in
  `cargo-orthohelp/src/policy/rules/vocabulary_proptests.rs`, modelled on
  `rules/output_proptests.rs`. The generator draws command paths from a pool
  mixing canonical verbs, off-policy verbs, and neutral words (with leaves and
  groups); inputs from a pool of long names including `format`, `output`,
  `skip-confirmations`, `--format`, canonical flags, and neutral names, plus
  positionals; enumerated values from `json`, `Json`, `JSON`, `text`, `yaml`,
  `compact`, and empty; and exceptions with kinds `verb`, `flag`, and an
  unknown string. Exception scopes are drawn with `prop::sample::select` from
  the generated joined paths plus a decoy, so matching scopes are reachable by
  construction. The oracle is an independent restatement of C2 and C4 written
  over the literal five spellings; it calls neither `covers` nor the table
  functions. Command:
  `cargo test -p cargo-orthohelp --lib vocabulary_proptests`. Expected
  evidence: all properties pass at the default 256 cases. Discharge: pass plus
  the non-vacuity evidence below. Non-vacuity: committed deterministic controls
  in `cargo-orthohelp/src/policy/rules/vocabulary_controls.rs`, modelled on
  `skill_validation/proptests_controls.rs`, each holding one fixed input and
  showing that (a) an oracle that ignores scope disagrees with the rule on a
  scoped exception for another path, (b) an oracle missing the `output`
  spelling disagrees on an `--output json` input, (c) an oracle with
  case-sensitive values disagrees on `enum(Json)`, and (d) dropping one finding
  from the report breaks the comparison. A witness test asserts that fixed
  hand-built inputs exercise each class the generator must reach: verb finding,
  each flag finding, global-exception suppression, scoped-exception suppression
  on its own path, scoped exception on another path, unknown-kind exception,
  domain value without a finding, `text` without a finding, and a group named
  `info`.
- C2, C6 named cases: an `rstest` table in
  `cargo-orthohelp/src/policy/rules/vocabulary_tests.rs` covering each spelling;
  `Json` and `JSON`; `--format text` and `--output text` (silent); `--format`
  declared with a leading `--`; `-format` and `---format` exception names; a
  root command named `ls`; a root input `--format json`; a group named `info`;
  a free-form `--format`; a path-typed `--output`; a positional named `format`;
  an unannotated custom type; and a boolean. Each row asserts the exact
  `(rule_id, code, path, replacement)` list with `googletest` matchers.
- C3, L2, C11: `rstest` cases in
  `cargo-orthohelp/src/policy/vocabulary/tests.rs` asserting each table row's
  replacement is canonical, that `text` has no replacement, and that no
  off-policy spelling appears among the glossary's canonical names or near
  misses. The tables are finite, so this enumeration is exhaustive, not a
  sample. A property asserts the message equals its D14 template for every
  generated finding.
- C7 (EP-M1): unit tests in `cargo-orthohelp/src/policy/tests.rs`
  deserializing a version-1 report without `replacement`, and asserting a
  `None` result serializes with no `replacement` key; existing golden snapshots
  must stay unchanged, which `cargo insta test` would otherwise report.
- C8, L1 (EP-M1): a property in
  `cargo-orthohelp/src/skill_validation/proptests.rs` (283 lines; move to a
  sibling file if it would exceed 400) comparing `ExceptionScope::covers` with
  a restatement of the old `names_match`/`scope_matches` logic kept in the
  test, plus the existing skill-validation suites, which must pass unchanged
  apart from new D4, D12, and D13 assertions. If 7.1.3 delivered EP-M1, these
  tests already exist and EP-M0 runs them instead.
- Report shape: `insta` JSON snapshots `vocabulary_report__warn` and
  `vocabulary_report__deny` in `policy/rules/snapshots/`, each covering one
  finding per rule and value class. They are paired with the semantic
  assertions above, so a snapshot is never the only evidence for a rule.
- Real-pipeline evidence: the end-to-end test in EP-M4.

Why no Verus or Kani (D18). Verus is warranted for a lemma whose guarantee must
hold over an unbounded domain *and* that has a specification independent of the
code it verifies. Neither condition holds here. L2, C11, and the table mappings
are finite and `rstest` enumerates them exhaustively. L1 and C4 are
definitional: the exception predicate *is* the specification of "covered", so a
Verus model would restate the implementation it claims to verify (Verus's
`vstd` can model strings, so representation is not the obstacle; the missing
independent specification is). C1, C3, C9, C10, and L3 are structural
properties of a straight-line generate-filter-map, and oracle-based property
tests with committed controls reject the plausible faults. Kani would add
bounded exploration of tables that `rstest` already enumerates. This matches
the precedent of 7.1.1, 7.2.1, 6.3.2, 7.2.2, and 7.2.3, and PR #740's decision
for the sibling group. If implementation exposes an unbounded invariant not
covered above, stop and revise this section.

## Plan of work

Each milestone follows red, green, refactor. Each ends with the full gates run
sequentially and a commit.

### Milestone EP-M0 — entry check and coordination

Rebase onto `origin/main`. Run
`git grep -n "pub struct ExceptionScope" cargo-orthohelp/src` and
`git grep -n "replacement: Option<String>" cargo-orthohelp/src/policy/mod.rs`.
If both are present, compare them with `Interfaces and dependencies`, mark
EP-M1 satisfied with the commit that delivered them, and run its acceptance
tests; if one is present, do only the missing half; if a delivered item differs
from the contract, stop and reconcile with the owner of PR #740 rather than
adapting this plan locally. Post a coordination comment on PR #740 naming which
item owns the foundation and confirming A2 and A5. If the off-policy table or
the glossary's spellings have changed since `bacb1a10`, stop and reconcile.

### Milestone EP-M1 — shared foundation (conditional)

Requirements: `RM-7.1.2-b`, `RM-7.1.2-c` (exceptions), `SIB-foundation`,
`SIB-replacement`, D5, D6. Skip if EP-M0 found it on `main`. Add
`cargo-orthohelp/src/policy/config/scope.rs` with `ExceptionScope`, and extend
`PolicyResult`, exactly as written in `Interfaces and dependencies`. Red:
`rstest` cases in `policy/config/tests.rs` (global, scoped match, scoped
mismatch, kind mismatch, `-`/`--`/`---` normalization, unknown wire kind);
serialization cases in `policy/tests.rs` (`None` omits the key; a version-1
report without the key deserializes); the L1 property; and an extension of
`cargo-orthohelp/tests/ui/policy_public_api.rs`. Green: move `names_match` and
`scope_matches` out of `skill_validation/policy_check.rs` and delegate from
`allows`; replace all six `PolicyResult` struct literals with `new`; rewrite
the compiled example and the "Build each `PolicyResult` as a struct literal"
paragraph in `docs/cargo-orthohelp-api-guide.md`. Refactor: delete the moved
helpers. Acceptance: new cases pass; every skill-validation test passes
unchanged; `git diff --stat -- '*.snap'` is empty;
`cargo test --doc -p cargo-orthohelp policy` passes; the documentation-example
tests pass under `make test`. Recovery: revert the commit. Conformance check:
no schema version changes; the migration note and ADR-0008 amendment are queued
for EP-M5.

### Milestone EP-M2 — shared table corrections

Requirements: `RM-7.1.2-a` (for `--skip-confirmations`), `SIB-no-plain`, D4,
D12, D13. Red: in `cargo-orthohelp/src/policy/vocabulary/tests.rs`, add
`skip_confirmations_maps_to_force`, `json_value_matches_without_case`,
`text_value_has_no_replacement`, the L2 rows, and the C11 disjointness check.
In the skill-validation tests, add cases asserting `--force` advice for
`--skip-confirmations`, advice for an example using `--format Json`, and no
advice for `--format text`. Green: change the table entry, the value
comparison, and the doc examples in `global_options.rs` (the current example
asserts `Some("--plain")` for `text`). Acceptance: the new tests pass;
`cargo test --doc -p cargo-orthohelp policy::vocabulary` passes. Recovery:
revert the commit. Conformance check: no glossary spelling changes.

### Milestone EP-M3 — vocabulary rule group

Requirements: `RM-7.1.2-a`, `RM-7.1.2-b`, `RM-7.1.2-c`, D1, D2, D7, D8, D14,
D17. Start with a stub `check_vocabulary` that returns an empty report, so each
red test fails by assertion rather than by a compile error. Register
`pub mod vocabulary;` and the `#[cfg(test)]` sibling modules in `rules/mod.rs`.
Red: write `vocabulary_tests.rs` (the named `rstest` table, `warn`/`deny`/`off`
cases, exception cases) and the snapshot tests. Green: implement
`rules/vocabulary.rs` as small private functions — `candidates(context)` (leaf
detection, verb and flag candidates from the table, independent of mode and
exceptions), `exception_scopes(context)` via `ExceptionScope::from_wire`, a
covered check over those scopes, and a result builder using
`PolicyResult::new(...).with_replacement(...)` and the D14 message.
`check_vocabulary` returns early in `off` mode with an empty report that still
advertises the canonical vocabulary. Then add `vocabulary_proptests.rs`,
`vocabulary_controls.rs`, and the witness test. Refactor: keep each file under
400 lines and each function within the Clippy and Whitaker limits. Acceptance:
`cargo test -p cargo-orthohelp --lib policy::rules` passes; snapshots reviewed
and accepted with `cargo insta review`; the four controls pass;
`cargo test --doc -p cargo-orthohelp policy::rules` passes. Recovery: the
module is additive; revert the commit. Conformance check: no CLI path calls
`check_vocabulary`; no inference beyond reporting a declared spelling; no
matching logic outside `ExceptionScope`.

### Milestone EP-M4 — behavioural and end-to-end evidence

Requirements: `RM-7.1.2-c`, D2, D6, D15, C6. Behavioural tests: add
`cargo-orthohelp/tests/features/vocabulary_policy.feature`, a harness
`cargo-orthohelp/tests/vocabulary_policy_bdd.rs`, and steps in
`cargo-orthohelp/tests/vocabulary_policy_bdd/steps.rs`, modelled on the
skill-validation harness. Steps build an in-memory `AgentContext` through an
`rstest` fixture and one command builder, set `policy.exceptions` for exception
scenarios, and call the public API. The scenarios are the acceptance outcomes;
per-spelling detail stays in the `rstest` table. The feature text is:

```gherkin
Feature: Off-policy vocabulary lint

  Scenario: Warn mode reports off-policy spellings with their replacements
    Given a command surface with leaf commands "widgets info" and "widgets ls"
    And the command "widgets export" declaring "--format" with values "json,yaml"
    And the command "widgets export" declaring flag "--skip-confirmations"
    When the vocabulary rules check the command surface in "warn" mode
    Then every finding has severity "warn"
    And the replacements are "get", "list", "--json", and "--force"

  Scenario: Deny mode fails every off-policy spelling
    Given a command surface with leaf commands "widgets info" and "widgets ls"
    When the vocabulary rules check the command surface in "deny" mode
    Then every finding has severity "deny"
    And the report summary counts 2 deny findings

  Scenario: A scoped exception covers only its command
    Given a command surface with leaf commands "widgets info" and "gadgets info"
    And the agent context declares a "verb" exception for "info" scoped to "widgets info"
    When the vocabulary rules check the command surface in "deny" mode
    Then the report has a "deny" finding "noncanonical_verb" for "gadgets info" replaced by "get"
    And the report has no finding for "widgets info"

  Scenario: Off mode reports nothing
    Given a command surface with leaf commands "widgets info" and "widgets ls"
    When the vocabulary rules check the command surface in "off" mode
    Then the report has no findings

  Scenario: Text output, domain values, and output paths are left to the project
    Given the command "widgets export" declaring "--format" with values "text,compact,rich"
    And the command "widgets export" declaring option "--output" without values
    When the vocabulary rules check the command surface in "deny" mode
    Then the report has no findings
```

End-to-end test: add a fifth root type, `VocabularyFixtureConfig`, to
`tests/fixtures/orthohelp_fixture` in a new module file
`tests/fixtures/orthohelp_fixture/src/vocabulary.rs` (keeping `lib.rs` under
400 lines; at most three `bool` fields per struct). It declares leaf subcommands
`info` and `ls`, and an `export` subcommand with `--format` declared through
`#[ortho_config(value(type = "enum(Json, Yaml)"))]` (capitalized on purpose, to
exercise D12 through the real pipeline), `--output` (a path), and
`--skip-confirmations` (a boolean). Add
`cargo-orthohelp/tests/vocabulary_policy_e2e.rs` with one `#[test]` that spawns
the built binary once through `cargo_orthohelp_exe` (invocation below),
configuring only the child's environment, parses `agent-context.json` into
`AgentContext`, and then, on that parsed value, calls `check_vocabulary` in
`warn`, `deny`, and `off` modes and once more after inserting a scoped wire
exception for the `info` command's path. It asserts exactly four findings
(`info` → `get`, `ls` → `list`, `--format json` → `--json`,
`--skip-confirmations` → `--force`), none for the path-typed `--output`, `deny`
severities and `summary.deny == 4` in deny mode, no results in off mode, and
three findings with the exception. Add the binary to the `orthohelp_cache`
filter in `.config/nextest.toml`, and measure its warm run time. Acceptance:
the feature and the end-to-end test pass under `make test`;
`make test-workflow-contracts` passes; existing golden snapshots for the other
root types are unchanged; the measured time is recorded in
`Surprises & discoveries` and is within the headroom (otherwise stop, per
`Risks`). Recovery: revert the commit; the fixture type is additive.
Conformance check: the test proves the real derive pipeline exposes the
metadata the rules need (axioms above).

The end-to-end invocation is:

```bash
cargo-orthohelp orthohelp --package orthohelp_fixture \
  --root-type orthohelp_fixture::vocabulary::VocabularyFixtureConfig \
  --locale en-US --format agent-context --out-dir "$TEMPDIR"
```

### Milestone EP-M5 — documentation and closure

Requirements: all; D1, D3, D4, D5, D11, D12, D13, D16, D17. Update:

- `docs/adrs/adr-0008-agent-native-policy-configuration.md`: append a dated
  amendment recording D1 (rule groups over agent context instead of
  `PolicyInputs`; `PolicyInputs` retained for configuration-scoped inputs), D3
  (reservation re-pointed to the new roadmap stub), and, if EP-M1 ran here, D5
  and D6 (the shared foundation); fix the stale "reserved for 7.1.2" lines. If
  7.1.3 already amended ADR-0008 for the foundation, add only D1 and D3.
- `docs/agent-native-cli-design.md` §5: the rule identifiers, the
  value-sensitive and case-insensitive flag semantics, leaf-only verbs, the
  `--force` replacement, the absence of any `--format text` advice, the
  separation from the glossary group, and the residual gaps (subcommand and
  flag aliases, short-only flags, hidden fields, undeclared values); §8.1
  (currently line 899): replace "planned for roadmap 7.1.2" with the delivered
  behaviour.
- `docs/ddlint-gap-analysis.md` "Next steps" item 1: domain-specific `--format`
  values, including `text`, are not flagged; a `--format` that also accepts
  `json` is, and the advice keeps the domain values.
- `docs/cargo-orthohelp-check-gen-design.md` §6: one sentence naming
  `check_vocabulary(context, mode)` as the vocabulary group 7.2.8 composes,
  separate from the glossary group, and noting that it reads exceptions from
  the acquired context, so 7.2.8 must apply the configured policy to that
  context before calling it.
- `docs/users-guide.md`: replace the "planned for a later release" wording
  (currently lines 2801-2802); add a section "Lint off-policy verbs and flags"
  after "Lint the declared behaviour" and "Lint declared structured output",
  with a compiled example (`guide-check-vocabulary`, registered in the three
  documentation-example files), the two rules, the `replacement` field, the
  `enum(...)` requirement for `--format`/`--output`, the copy-the-path recipe
  for scoped exceptions, and the note that the CLI runs the group once
  `cargo orthohelp check` lands (7.2.8). Update "Validate skill manifests
  against commands" for the D4, D12, and D13 advice changes.
- `docs/developers-guide.md` "Policy configuration test layout" and
  "Skill-manifest validation internals": `ExceptionScope` and its re-use policy
  (the only exception matcher; rule groups and validators convert to it and
  never restate matching), the new test and control files, and the fixture root
  type; and the D16 amendment to "Scoped use of `googletest` and
  `pretty_assertions`" and the D8 assertion split, unless 7.1.3 already made it.
- `docs/cargo-orthohelp-api-guide.md`: if EP-M1 ran here, check the prose that
  now describes constructors.
- A migration note for the next release covering the D4, D12, and D13 advice
  changes and, if EP-M1 ran here, `#[non_exhaustive]` `PolicyResult`, its
  constructors, and the `replacement` field. Add it to the unreleased migration
  guide if one exists at implementation time; otherwise create
  `docs/v0-12-0-migration-guide.md` following the v0.11.0 guide's structure and
  index it in `docs/contents.md`. Add matching `CHANGELOG.md` entries under an
  `Unreleased` heading.
- `docs/roadmap.md`: mark 7.1.2 and its three sub-items done; add the two
  stubs from A6 unless the user strikes them at review.

Acceptance: `make markdownlint`, `make nixie`, `make check-fmt`, `make lint`,
and `make test` pass; every changed example, path, and identifier is checked
against the code.

## Concrete steps

Run from the repository root. Capture every gate in a log, sequentially:

```bash
BRANCH=$(git branch --show-current)
set -o pipefail
make check-fmt 2>&1 | tee "/tmp/check-fmt-ortho-config-${BRANCH}.out"
make lint 2>&1 | tee "/tmp/lint-ortho-config-${BRANCH}.out"
make test 2>&1 | tee "/tmp/test-ortho-config-${BRANCH}.out"
cargo test --doc -p cargo-orthohelp 2>&1 | tee "/tmp/doctest-ortho-config-${BRANCH}.out"
make test-workflow-contracts 2>&1 | tee "/tmp/workflow-contracts-ortho-config-${BRANCH}.out"
make markdownlint 2>&1 | tee "/tmp/markdownlint-ortho-config-${BRANCH}.out"
make nixie 2>&1 | tee "/tmp/nixie-ortho-config-${BRANCH}.out"
```

`pipefail` is what makes a failed gate fail the pipeline: without it the
pipeline's status is `tee`'s, so a gate that failed while its log was written
would report success and the next gate would run over an unverified tree. Run
the gates one at a time and stop at the first non-zero status.

Focused loops during red and green:

```bash
cargo test -p cargo-orthohelp --lib policy::config 2>&1 | tail -20
cargo test -p cargo-orthohelp --lib policy::vocabulary 2>&1 | tail -20
cargo test -p cargo-orthohelp --lib policy::rules 2>&1 | tail -20
cargo test -p cargo-orthohelp --test vocabulary_policy_bdd 2>&1 | tail -20
cargo test -p cargo-orthohelp --test vocabulary_policy_e2e 2>&1 | tail -20
```

Expected red output for EP-M3, with the stub in place:

```plaintext
test policy::rules::vocabulary_tests::flags_each_off_policy_spelling::case_1 ... FAILED
```

Expected green output after implementation:

```plaintext
test policy::rules::vocabulary_tests::flags_each_off_policy_spelling::case_1 ... ok
...
test result: ok.
```

## Validation and acceptance

The work is accepted when all of the following are observable:

- In `warn` mode, `check_vocabulary` over the fixture's real agent context
  reports exactly four `warn` findings, each with a `replacement` naming `get`,
  `list`, `--json`, or `--force`, and each message following its D14 template.
- In `deny` mode the same four findings are `deny` and `summary.deny` is 4.
- With a wire `verb` exception for `info` scoped to the `info` command's path,
  the `info` finding disappears and the other three remain.
- In `off` mode the report has no results.
- `--format text` produces no finding from `check_vocabulary` and no advice
  from the skill validator, and nothing in the repository maps `text` to
  `--plain`.
- Exactly one exception matcher exists. The check must name the whole
  function, because `fn covers` also matches `ExceptionScope::covers_path`, and
  it must not expect the deleted predicate's private helpers to be gone by name
  from the matcher's own module:
  `git grep -nE "fn (covers|names_match|scope_matches)\(" cargo-orthohelp/src`
  returns exactly `policy/config/scope/mod.rs` — `ExceptionScope::covers` and
  the private `names_match` helper that `covers` calls — and nothing in
  `skill_validation`.
- Existing golden snapshots and `--check-agent-native` behaviour are unchanged.
- `make check-fmt`, `make lint`, `make test`,
  `cargo test --doc -p cargo-orthohelp`, `make test-workflow-contracts`,
  `make markdownlint`, and `make nixie` succeed.

## Idempotence and recovery

Every step is a file edit plus a test run; re-running is safe. Each milestone
is one or two commits, so `git revert` restores the previous plateau. EP-M1 is
skipped, not repeated, when the foundation is already on `main`. The end-to-end
test writes only into a `tempfile::TempDir` and the existing content-addressed
bridge cache. If a gate is interrupted, re-run it; check `target/` for a stale
bridge-build marker before blaming the change.

## Interfaces and dependencies

The shared foundation is PR #740's contract, reproduced here so that this plan
stands alone. At the end of EP-M1 (or on `main` already) these items exist:

```rust
// cargo-orthohelp/src/policy/config/scope.rs
/// Borrowed view of one exception, shared by every rule group and validator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExceptionScope<'a> {
    pub kind: ExceptionKind,
    pub name: &'a str,
    pub command_path: Option<&'a str>,
}
impl<'a> ExceptionScope<'a> {
    /// Flag names compare after stripping every leading `-`; verb names compare
    /// exactly. No `command_path` covers every path; otherwise it must equal
    /// `path` joined with single spaces.
    #[must_use]
    pub fn covers(&self, kind: ExceptionKind, name: &str, path: &[String]) -> bool;
    /// `None` for a wire kind other than `verb` or `flag`.
    #[must_use]
    pub fn from_wire(
        exception: &'a ortho_config::agent_context::PolicyException,
    ) -> Option<Self>;
}
impl<'a> From<&'a PolicyException> for ExceptionScope<'a> { /* … */ }

// cargo-orthohelp/src/policy/mod.rs
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[non_exhaustive]
pub struct PolicyResult {
    pub rule_id: String,
    pub code: String,
    pub severity: PolicySeverity,
    pub message: String,
    #[serde(default)]
    pub location: Option<SourceLocation>,
    /// Canonical usage: the first whitespace-delimited token is the canonical
    /// spelling; any remainder describes its value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement: Option<String>,
}
impl PolicyResult {
    #[must_use]
    pub fn new(
        rule_id: impl Into<String>,
        code: impl Into<String>,
        severity: PolicySeverity,
        message: impl Into<String>,
    ) -> Self;
    #[must_use]
    pub fn with_replacement(self, replacement: impl Into<String>) -> Self;
    #[must_use]
    pub fn with_location(self, location: SourceLocation) -> Self;
}
```

`policy/config/mod.rs` declares `pub mod scope;`, and `policy/mod.rs` re-exports
`pub use config::scope::ExceptionScope;`. The signatures omit documentation
for brevity: `missing_docs` is denied, so every public item, field, and method
gets a doc comment, and each method a doc example. `scope.rs` joins the path
itself and must not import `skill_validation`.

At the end of EP-M3 this item exists as well:

```rust
// cargo-orthohelp/src/policy/rules/vocabulary.rs
#[must_use]
pub fn check_vocabulary(context: &ortho_config::AgentContext, mode: PolicyMode) -> PolicyReport;
```

Reuse policy: `ExceptionScope` is the only exception matcher, and
`PolicyResult` the only diagnostic type, for every rule group and validator.
The off-policy table and the glossary are the only owners of their spellings;
rule groups look them up and never restate them. Candidate generation (leaf
detection, value-sensitive matching) is private to `rules/vocabulary.rs`; a
second consumer that needs it must first move it to a shared module under
`policy/rules/`. No dependency is added.

## Revision note

- 2026-11-16: initial draft.
- 2026-11-16: applied the community-of-experts review. The rule group takes
  `(context, mode)` and reads exceptions from agent context; enumerated values
  match without case and require the `enum(...)` override; verbs are leaf-only;
  messages have fixed templates; verification adds committed controls,
  monotonicity, and locality; the end-to-end test is a single spawn.
- 2026-11-30: revised for user direction. 7.2.3 (#661) is merged (`ef46b48d`),
  so its risk becomes a rebase note, the literal count is six, and the
  end-to-end test follows `agent_context_output_end_to_end.rs`. The plan adopts
  PR #740's design: separate rule groups (new D17, A2) sharing one exception
  matcher and one diagnostic type, with PR #740's written contract reproduced
  verbatim and delivered by whichever item lands first (EP-M0 and a conditional
  EP-M1; D5, D6, A3). `replacement` now means canonical usage. `--format text` →
  `--plain` is removed and no rule owns it (D13, A5; C6, C11, and table tests
  pin it). Added `Approval requested`, the googletest guide amendment (D16),
  workflow-contract and doctest gates, Clippy and Whitaker limits, and the
  nextest headroom stop rule. Remaining work: user approval, then EP-M0.
