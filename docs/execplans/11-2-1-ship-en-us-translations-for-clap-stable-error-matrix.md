# Ship the en-US clap error matrix (11.2.1)

Status: IN PROGRESS

The matrix, the en-US strings, the runtime consultation, the pre-publication
gate, the consumer and developer documentation, and the roadmap checkbox are
all in place; M3 is delivered and delivery continues through review and merge.
The branch was first replayed onto `origin/main` at `0dbd7bd7`, after main
released v0.11.0 and published its own ADR-0023, so this branch's notes were
re-versioned to v0.12.0 and its gate ADR was renumbered then to 0024. It now
sits on `origin/main` at `4513bf4e`, and the gate ADR is **ADR-0033**: main has
since published ADR-0024 through ADR-0032, so the renumbers at each replay
followed, most recently past main's ADR-0030, ADR-0031 and ADR-0032. Candidate
`a0ba5f1b` passed the full nine-gate certificate; its two documentation
successors `6d421d5f` and `5ab1e7e9` are green in hosted CI and were certified
for the Markdown gates alone, as Progress records. A whole-plan assessment of
`5ab1e7e9` then returned "not yet complete" with two fail-closed gaps in the
source walk, both repaired in a candidate that passed its own nine-gate
certificate and a hosted run including CodeScene. The replayed candidate
`02c37347` has since passed the same certificate, and the published head
`4908409f` — that candidate plus its record — is green on every hosted job. A
whole-plan assessment of `4908409f` then returned "not yet complete" with two
further fail-closed gaps in the source walk, both repaired with a control
apiece in candidate `b3b9d21f`, which passed the same certificate and a hosted
run. A whole-plan assessment of `b3b9d21f` then returned "not yet complete"
with two more: a local `macro_rules!` that shadows the standard macro an inert
list trusts, and a conditional inline module whose declared file the walk
skipped. Both are repaired in code head `2522013d`, which carries a full local
certificate, and the record head `213fd827` is green on every job of the
pull-request lane (2026-11-20). The hosted CodeScene check then flagged one
advisory duplication in the new symlink controls; candidate `bb0fa4a3` extracts
their shared staging, passed the re-taken certificate, and is green on every
hosted job including CodeScene (2026-11-20), as Progress records. A further
assessment on candidate `0895fffc` found two fail-closed gaps in the macro and
symlink controls. The code head in this branch's next commit repairs both —
macro names resolve against the definitions textually in scope at each call,
the macro names a call's arguments invoke are resolved too, and each symlink
control's target resolves to the inventory it hides — with a control for each
and with non-vacuity probes (2026-11-20), as Progress records. The code head
`09a82c4e` carries the full certificate, including the standalone
`make boundary` that admission saturation had blocked, and is green on every
hosted job including CodeScene and Gecko (2026-11-20). A whole-plan assessment
of `8055cee0` then reported that an explicit `use` item can rebind a built-in
derive name to a procedural macro and that the plan's `Status:` line carried a
value outside the permitted set; both are repaired in the Round-21 candidate,
as Progress records.

This ExecPlan is a living document. Keep Constraints, Tolerances, Risks,
Progress, Surprises & discoveries, Decision log, Outcomes & retrospective,
Conformance basis, and Verification plan current at every milestone.

## Purpose / big picture

Consumers will be able to enumerate the clap error kinds supported by this
release, identify which Fluent message to override, and receive embedded en-US
text for every non-display error. Help and version requests will pass through
untouched. A pre-publication test gate will compare the source inventory for
the supported clap identity with its reviewed count and fail when that
inventory changes. A compile-time assertion will separately ensure that the
matrix length equals that reviewed count. This is roadmap task 11.2.1 only.

The deliverable of this branch is the feature, its pre-publication gate, and
the governing documents that describe them. M0 established that the approved
build-time mechanism cannot bind consumers to their governing Clap resolution.
At the user's request the pre-publication workspace gate replaced it, and M0.1
amended the design, recorded ADR-0033, and reconciled the roadmap and the
developers' guide. M1 onward implements the matrix, strings, runtime
integration, and gate.

## Constraints

Implement the public matrix and en-US strings from
[CLI localization design](../cli-localization-design.md) §§6.1 and 6.2. Replace
§6.1.1's unsupported consumer build-script binding with a pre-publication
workspace gate. The gate must read the governing workspace `Cargo.lock` for the
selected production `clap` package identity (version, source, checksum) and its
`clap` → `clap_builder` dependency edge, then cross-check the resolution with
`cargo metadata --locked --offline` using the workspace's production
target/features. Resolve the metadata `manifest_path` for that exact
`clap_builder` package and count its top-level `ErrorKind` variants with `syn`.

Support only an explicitly reviewed identity and an unambiguous, audited
variant inventory. Fail the gate on unknown or overridden identities,
lock/metadata/source/edge mismatches, ambiguous resolution, or cfg-dependent
declarations whose complete inventory has not been audited. The parser counts
every declared variant without classifying display-only entries. Keep a
reviewed test constant for the supported identity's variant count.
Independently require the source count to equal that reviewed count, then use
`static_assertions::const_assert_eq!(CLAP_ERROR_IDS.len(), CLAP_ERROR_KIND_COUNT)`
to compare the matrix length to the reviewed constant. Source growth therefore
fails the publication gate until reviewed and the constant is deliberately
updated; the compile-time assertion alone does not detect dependency source
growth.

This gate describes the repository's selected workspace resolution at
publication time. It does not claim to identify an external consumer's Clap
resolution or reject that consumer's build. Do not add `build.rs`, `rustc-env`,
`OUT_DIR` count artefacts, or a consumer-side identity rejection. Do not use an
unbound hard-coded count, registry-directory glob, enum discriminant maximum,
or a second independently resolved dependency as the authoritative inventory.

Preserve the four existing Fluent identifiers and their argument contracts.
Ship en-US strings unconditionally. Add the public enum and constant through
both existing export layers. Use the matrix as the runtime mapping authority;
all three display-only entries bypass lookup and return the original error. The
publication gate detects a changed supported source inventory before release;
runtime builds retain the crate's existing fallback behaviour for any kind the
current matrix does not translate. Do not implement the coverage-report
builder, richer clap context preservation, locale lifecycle, embed bridge, or
derive work. Those belong to other roadmap entries.

Keep the declared MSRV, Rust 1.89, and validate with the workspace toolchain in
`rust-toolchain.toml` (currently Rust 1.99); retain caret dependency
requirements. Do not change the toolchain, compiler admission, shared Cargo
cache, or Whitaker installation. Use capability-oriented filesystem access and
UTF-8 paths in new Rust test tooling. New Rust files must have module
documentation and remain at most 400 lines. Do not add runtime or build
dependencies for source inspection. Keep `cargo_metadata` and `syn` scoped to
the publication gate and its tests, and `static_assertions` scoped to the
matrix test.

Implementation uses test-first development. Do not commit an intentionally
failing red stage. Every code milestone must pass sequential `make check-fmt`,
`make test`, `make typecheck`, and `make lint` before its commit. Use the
scrutineer agent for full gates and keep logs under `/tmp`; build products stay
under `target/`.

## Tolerances (exception triggers)

Stop implementation and set this plan to BLOCKED if the publication gate cannot
uniquely match the locked production facade edge to an explicitly supported
`clap_builder` identity, resolve its source manifest, or count its complete
`ErrorKind` inventory. Unknown identities, source overrides, mismatches,
ambiguous graphs, and unaudited cfg-dependent declarations must fail closed. Do
not claim or add a downstream consumer rejection guarantee. Record the evidence
and return to the design owner if the selected workspace-gate contract cannot
be met. Escalate public APIs beyond the requested enum and constant, changes
outside the runtime localizer, publication-gate/test support, and their
documentation, toolchain changes, or dependencies outside the test-only
candidates listed below. There is no time limit. Infrastructure failures are
blocked validation, not permission to weaken a gate. Disk exhaustion requires
stopping and reporting.

## Risks

- High impact, **realized and addressed by the selected plan revision**
  (2026-11-09): a dependency build script cannot establish the consumer's
  governing resolution. M0 found this limitation for external path and
  unpacked-package consumers; the workspace probe could observe its governing
  resolution. The selected contract checks the repository's supported workspace
  resolution at publication time only; see "M0 outcome". It makes no claim
  about arbitrary downstream dependency graphs.
- High impact, medium likelihood: equal matrix and enum lengths can conceal a
  duplicate plus an omission. Test uniqueness and exact inventory agreement.
- Medium impact, high likelihood: clap does not supply every context variable
  for every error construction. Inventory real contexts before writing FTL;
  generic errors must render without unresolved Fluent variables.
- Medium impact, medium likelihood: the reviewed count can become stale after
  a lock, source, patch, or Cargo configuration change. Recompute source
  inventory in the publication gate and fail when it differs from the reviewed
  identity record; never accept stale count evidence.
- Medium impact, medium likelihood: changing the missing-argument help variant
  to pass-through affects existing BDD expectations. Update those expectations
  deliberately while retaining actual `MissingSubcommand` translation tests.
- Medium impact, medium likelihood, and outside this change's control: the
  Windows `nested-cargo-builds` setup script has little headroom left. It
  passed this branch's rerun at 716 s against its 900 s allowance, and failed
  outright at 897 s on the prior attempt, while the same script passed at 637 s
  on PR #710's green run. The allowance and the warm-up's membership belong to
  main's NC-010 work, so a slower runner can fail this job on any branch; the
  remedy is that work, not a change here.

## Progress

- [x] (2026-10-14) Read repository guidance and requested skills; renamed
      branch.
- [x] (2026-10-14) Gathered CodeGraph and Wyvern source/documentation evidence.
- [x] (2026-10-14) Checked Cargo and clap documentation through Firecrawl.
- [x] (2026-10-14) Completed six-perspective expert review and incorporated
  its fixture, identity, failure-diagnostic, and invalidation findings.
- [x] Publish this plan in draft PR #588.
- [x] (2026-11-08) Rebase the published draft plan on PR #651 (`ddba3578`) and
      refresh its baseline and integration contracts.
- [x] (2026-11-09) Rebase onto the timeout-fix branch for PR #664.
- [x] Retarget draft PR #588 to `issue-644-nested-cargo-timeouts`.
- [x] Complete fresh formatting, lint, typecheck, and full test validation on
  parent `501ab831`.
- [x] Validate documentation and workflow contracts; prepare the revised plan
  for publication.
- [x] (2026-11-09) Obtain explicit implementation approval.
- [x] (2026-11-09) M0: investigate identity-manifest and facade-edge
      feasibility; original build-time mechanism reached its stop condition.
- [x] (2026-11-09) Select the pre-publication workspace gate after M0.
- [x] (2026-11-09) M0.1: amended design §6.1.1, §6.1, and §12; recorded
      [ADR-0033](../adrs/adr-0033-pre-publication-clap-coverage-gate.md);
      reconciled roadmap 11.2.1 and the developers' guide; indexed the ADR.
- [x] (2026-11-10) M1: implemented the canonical matrix, the ten new en-US
      strings, runtime consultation, and the V1–V3 tests. The matrix,
      translation, display-only, BDD, and CLI suites pass; both negative
      controls turned the intended assertions red and the restored tree went
      green again.
- [x] (2026-11-10) M1 follow-up: the full workspace test run exposed
      `examples/hello_world`, which still expected a missing-input parse error
      to carry consumer copy. Realigned the example with the sentinel contract
      (its consumer override now targets `clap-error-invalid-subcommand`) and
      updated design §4.12 and the users' guide; `hello_world --lib` is green.
- [x] (2026-11-14) M1 committed as `54a7e97e` after a full gate certificate on
      frozen tree `2f37742e`: `check-fmt`, `typecheck`, `lint`, `test`,
      `markdownlint`, and `nixie` all passed, plus `cargo test -p ortho_config
      --doc` (80 passed). `make test` reported 2468 passed, 0 failed, 37
      ignored across 112 binaries, with the pytest step green (119 passed, 16
      skipped). `clap_error_matrix` (22), `clap_error_translations` (21),
      `clap_error_cli` (5), and `localised_help` (19) all executed.
- [x] (2026-11-14) M2: added the test-only publication gate.
      `clap_error_coverage` reads `cargo metadata --locked --offline`, resolves
      `clap` and `clap_builder` across the normal facade edge, cross-checks
      both against the workspace lock (version, source, checksum, and edge),
      locates the `ErrorKind` source through metadata's `manifest_path`, and
      compares the `syn`-parsed variant count with `CLAP_ERROR_KIND_COUNT`. The
      same constant drives `static_assertions::const_assert_eq!` in the matrix
      test. Committed fixtures cover the supported and an unknown identity,
      checksum and source drift, a missing facade edge, an ambiguous builder,
      variant drift, a feature-gated variant, a duplicate definition, a file
      without a definition, and malformed input; three `proptest` properties
      cover declaration order, shape, comments, discriminants, conditional
      variants, and truncation. The target reports 17 passed. Controls: 16 in
      place of 17 failed the const assertion with `E0080` at the assertion
      line, and replacing the `DisplayVersion` matrix row with a duplicate
      `DisplayHelp` row at unchanged length failed `matrix_kinds_are_unique`,
      `display_only_rows_are_the_three_render_variants`, and the
      `display_version` inventory case. Both mutations were restored.
- [x] (2026-11-15) M2 committed as `d726f3cc` (25 files). The first gate run
      failed `lint` on two Clippy diagnostics in the new proptest helper
      (`doc_markdown` on `ExecPlan`, `collapsible_if` at the gate insertion);
      after backticking the term and folding the nested `if` into a let-chain,
      a full re-run on frozen tree `39cd27c3` passed all seven gates:
      `check-fmt` (2 s), `typecheck` (1 s), `lint` (36 s, including Whitaker and
      docstring coverage 598/598), `boundary` (45 s, 35 passed), `test` (256 s,
      116 green suite results, pytest 119 passed), `markdownlint` (12 s), and
      `nixie` (1 s). The frozen tree re-derived identically after the last
      gate.
- [x] (2026-11-15) M3: reconciled the consumer and developer documentation.
      `docs/users-guide.md` gained the enumeration example, the 17-row
      `ErrorKind` outcome table, the four historical identifiers, override
      guidance built on `FluentLocalizer::with_en_us_defaults`, the display-only
      handling, the missing-input help change, and the fallback. The example is
      registered as `guide-clap-error-matrix` in its fence marker, in
      `SIMPLE_RUNS`, in `STANDARD_RUST_EXAMPLES`, and in
      `EXPECTED_EXAMPLE_IDS`, so both documentation-example targets execute it
      rather than only list it. `docs/developers-guide.md` documents gate
      ownership, prerequisites, the two run commands, a refusal-to-repair
      table, and the seven-step procedure for a new clap variant;
      `docs/repository-layout.md` inventories the new target;
      `docs/cli-localization-design.md` §6.1.1 names where the reviewed identity
      and count live; `CHANGELOG.md` records the added coverage and the changed
      missing-input behaviour. Roadmap 11.2.1 and its three sub-items are
      checked, with their finding and validation notes. A full seven-gate
      certificate on frozen tree `529721bb` is green: `check-fmt` (1 s),
      `typecheck` (2 s), `lint` (10 s, including rustdoc, Clippy, Whitaker, and
      docstring coverage 598/598), `boundary` (13 s, 35 passed, 7 ignored),
      `test` (171 s, 116 green suite results, the documentation-example targets
      at 58 passed/13 ignored and 14 passed, pytest 119 passed), `markdownlint`
      (18 s, 99 files, spellcheck and `typos.toml` unchanged), and `nixie`
      (2 s). The frozen tree re-derived identically after the last gate.
- [x] (2026-11-15) M3 follow-up: local review, rebase, and review repairs.
      A local `coderabbit review --agent` pass covered all 62 changed paths
      across the eight branch commits (`501ab831..ee3eed22`, CLI 0.9.5, exit 0,
      357 s) and raised seven findings. Four were actioned, three were
      dispositioned with evidence. Actioned: the ADR link in
      `docs/cli-localization-design.md` used `../adrs/` from inside `docs/`;
      `clap_error_cli` now builds and runs its fixture through
      `test_helpers::process::run_with_deadline`; the fixture executable is read
      back from Cargo's JSON artefact stream instead of being derived from the
      test binary's own directory, which was wrong for a release or cross-target
      run; and `load_metadata` now runs `cargo metadata` through the same
      deadline-bounded runner using `MetadataCommand::cargo_command`. Two
      assertion groups gained expectation-specific messages. Dispositioned: the
      claim that six `Cargo.lock` fixtures are untracked is false (`git
      ls-files` lists all six and none is ignored), and two findings prescribed
      a helper that did not exist at the reviewed commit. The branch was then
      rebased onto `origin/main` (`959dbd7e`, containing PR #664 as squash
      `eaf4c028`); the four timeout-fix commits were dropped as already
      squashed. The rebase exposed an ADR number collision — main had taken
      0018 and 0019 — so this branch's ADR moved to `adr-0020-pre-publication-
      clap-coverage-gate.md` (since 0022, per the rebase entry below) and every
      reference was renumbered in the same commits. The first full certificate
      on the rebased candidate (`89613ae2`) was green on six gates and red on
      `make lint`: Whitaker's `conditional-max-n-branches` rejected the
      three-term predicate in `reported_executable`. The predicate is now split
      into named one- and two-term helpers, and the record selection runs
      through `filter_map`/`filter`/`find_map` so no redundant closure remains
      for Clippy. `lint-clippy`, `lint-whitaker`, `docstring-coverage`, and the
      five-case CLI suite all pass on the repair. Full re-gating follows.
- [x] (2026-11-15) Second local review round and its dispositions. A second
      `coderabbit review --agent` pass over `959dbd7e..8b1761e6` (62 files, CLI
      0.9.5, exit 0, 408 s) raised four findings. Three were actioned. The
      gate's `cargo metadata` call gained `--filter-platform host-tuple`: an
      unfiltered resolve includes every target, and an offline run fails when a
      dependency for another platform was never fetched, which the Linux CI
      cache cannot guarantee. The shared runner's documentation no longer
      claims output bounding — the runner retains each stream's complete
      output, so its deadline bounds time rather than bytes. The matrix test
      dropped `googletest`/`pretty_assertions` in favour of the standard
      `assert_eq!`, matching the developers' guide's scoping of those crates to
      the profile tests. One finding was declined: it read "an incomplete
      locale and the embedded en-US catalogue" as a non-en-US locale, but the
      scenario is titled "An unavailable override retains usable English" and
      asserts that a missing consumer override falls back to the embedded en-US
      message; the non-en-US path is covered by
      `unavailable_locale_retains_the_stock_diagnostic` and by the translation
      suite.
- [x] (2026-11-15) Third local review round and its dispositions. A third
      `coderabbit review --agent` pass over `959dbd7e..984a25d1` (62 files, CLI
      0.9.5, exit 0, 397 s) raised three findings. Two were actioned. The
      renumber left the gate ADR's heading reading `ADR 0018` while its
      filename and every inbound link said 0020; the heading now agrees.
      `run_fixture` clears the child's environment before injecting the locale
      and `NO_COLOR`, so a variable inherited from the developer's shell cannot
      reach the rendering under test; the child-only mutation is the
      repository's stated exemption. The third finding is declined as false:
      it reports that no file under `tests/fixtures/clap_publication` is
      tracked, while `git ls-files` lists all twelve at `984a25d1` and nothing
      ignores them. That is the second round in which this reviewer reported
      tracked fixtures as untracked, so the claim is a review-tool artefact
      rather than a repository state.
- [x] (2026-11-15) CodeScene repair before readiness. `cs delta 959dbd7e
      4cbce31f` reported two introduced findings, both in new test modules:
      `Large Method` on `parse_error` (70 lines against a 70-line threshold)
      and `Bumpy Road Ahead` on `render_enum` (two nested conditional blocks).
      The reproducer table split into value and structure families behind one
      `reproducer` selector, and the enum renderer split into gate, variant,
      and unit-variant writers. `cs review` now reports 10.0 with no findings
      for both files, and the mutable working tree's delta is empty.
- [x] (2026-11-15) Lint repair on the CodeScene commit. The refactor's
      `reproducer` selector ended in `.unwrap_or_else(|| panic!(..))`, which
      Whitaker's `no_unwrap_or_else_panic` denies, so `make lint` stopped
      before `docstring-coverage`. Rewriting it as a `match` instead tripped
      Clippy's `clippy::option-if-let-else`, which prescribes
      `Option::map_or_else`; both lints are satisfied by a `let-else` binding
      that panics in its else block. `make lint` then passed with
      `docstring-coverage` at 100.0%, and the `clap_error_translations` suite
      passed 21 of 21.
- [x] (2026-11-15) Hosted workflow-contract repair. `build-test (linux)` on
      `4cbce31f` failed its "Workflow contract tests" step:
      `child_cargo_tier_test.py` reads child-cargo binaries from the Rust
      sources and found `clap_error_cli` and `clap_error_coverage` each on the
      profile's 600 s base allowance. Both now take the class's 960 s entry in
      `.config/nextest.toml`. They stay out of the `orthohelp_cache` group
      because neither clears `target/orthohelp` nor builds against
      `target/documentation-examples/v2`, so the developers' guide records the
      class as wider than the group instead of claiming the two coincide.
      Lesson for the gate brief: `make test-workflow-contracts` is a
      `build-test` step that no target in the seven-gate certificate ran, so a
      green local `make test` could not see this class of failure.
- [x] (2026-11-15) Rebase onto `f086edc9` and the second ADR renumber. The
      `0dffb908` certificate went stale for hosting reasons rather than a
      defect: PR #615 merged as `f086edc9` after that head was published, the
      PR turned `mergeable=false`, and GitHub creates no `pull_request` run for
      a conflicting PR, so the "Workflow contract tests" step could not be
      confirmed on the branch head. The 15 commits were replayed onto
      `f086edc9`; the only conflict was `docs/contents.md`, where main's new
      ADR-0020 (lock evidence newtypes) and ADR-0021 (test seams) entries
      collided with this branch's ADR-0020. Both sides were kept, and the gate
      ADR then moved to `adr-0022-pre-publication-clap-coverage-gate.md` with
      its heading and every inbound reference renumbered in one commit — the
      design, `docs/contents.md`, the developers' guide, the `CHANGELOG`, the
      `ortho_config` manifest comment, the gate and fixture module docs, and
      this plan. The lock-evidence references in `evidence_trybuild.rs` and
      ADR-0021 keep 0020, so the sweep was by exact filename and by the
      documents that name the gate, not by number alone.
- [x] (2026-11-15) Boundary flake classified; the hosted Lint red attributed
      to a base-layer rule change. The first eight-gate certificate run on
      `33d3a26f` was red on `make boundary` only: the allowance probe
      `an_allowance_spent_while_waiting_is_reported` exhausted its 600 s
      in-process `NESTED_CARGO` acquisition while the serialized suite ran
      678.47 s from a cold fixture. An isolated re-run of that gate on the same
      head, with nothing else running, passed in 21.64 s of test time (44
      passed, 0 failed, 10 ignored), so the failure is cold-host contention
      rather than a defect in the candidate. The remaining red is hosted and is
      not this branch's: the `build-test (linux)` Lint step reports 11
      `bumpy-road-function` errors in `ortho_config_macros/src/derive/parse/*`,
      a rule introduced by Whitaker's rolling suite at `880939d1`, published
      04:14:59Z on 2026-11-15. A dispatched CI run on `main` at `f086edc9`
      reports the same step failing, as do unrelated PRs #694 and #592, so no
      branch change can clear it; the local Whitaker install predates the rule,
      and the wrapper refuses to pin a suite that is published as a rolling
      release. Recorded as a blocker with the upstream owner rather than
      silenced by threshold tuning or an `allow`.
- [x] (2026-11-15) Whole-plan assessment answered: three in-scope findings
      repaired, two documentation items actioned, one item rebutted. The
      assessment of `f5e23086` (Assessment-ID
      `EP-11-2-1-whole-plan-f5e23086-20261115T0544Z`) returned "not yet
      complete".
      - F1, the source inventory counted an `ErrorKind` that a file-level
        `#![cfg]` or a conditional `mod` hop could exclude from the build. The
        gate now walks plain `mod` declarations from `lib.rs`, refuses a
        declaring file it cannot certify as unconditionally compiled, and
        treats `#[cfg_attr(cond, ..)]` as conditional only when it applies a
        nested `cfg`, so clap_builder's `#![cfg_attr(docsrs, feature(doc_cfg))]`
        still counts. Six committed `module_tree` fixtures prove the counted
        chain, the conditional hop, the orphan declaration, the file-level
        gate, the inline hop, and a tree with no crate root.
      - F2, the rendering suite neither asserted that each reproducer returned
        the kind under test nor pinned the display-only rows, and the real
        help, version, and missing-input paths had no zero-lookup witness of
        their own. `parse_error` now asserts the kind, the snapshot carries all
        17 matrix rows in review order, and a case table drives the three
        display-only kinds through real parses, asserting kind, unchanged text,
        exit status, stream selection, context, and zero catalogue lookups
        against a conspicuous localizer.
      - F3, `clap_error_cli` used a process-local `OnceLock` while nextest runs
        each case in its own process, and its 240 s child deadline left the
        wait charged to nobody. Fixture builds now take an advisory `fs4` lock
        opened beside the test binary, the one path every process of a run
        agrees on, and a 600 s budget covers both the wait and the build inside
        nextest's 960 s allowance. A unit case proves a held lock blocks a
        second acquisition.
      - Documentation: the v0.11.0 migration guide gains §8 and an impact row
        for overrides of `clap-error-missing-subcommand`, whose missing-input
        effect is gone, and the developers' guide records the module-chain
        certification and its two new refusals.
      - Rebutted: the "no committed `trybuild` UI coverage" item. V1 and V2 ask
        for observed and recorded negative controls — a 16-row matrix and a
        duplicated display row — both of which the M2 record holds; neither
        milestone asks for a committed `trybuild` fixture.
      - Gate repairs on the repair commit itself. The first certificate on
        `a391e752` was red on `make lint` with four denied Clippy findings in
        the new test-support modules — two `shadow_unrelated` closures,
        `excessive_nesting` on the module-file loop, and `or_fun_call`. All
        four were corrected in place rather than allowed. The amended head
        `d37d1d15` then certified Clippy, rustdoc, and `make test`, but
        Whitaker's `no_std_fs_operations` rejected `std::fs::File` in the
        fixture build lock: cap-std exposes no locking API and `fs4` locks a
        `std::fs::File` and nothing else. The lock moved into its own
        `clap_error_cli::fixture_build_lock` module, exempted through a narrow
        `excluded_paths` entry with its rationale, keeping every other file in
        the suite under the capability policy.
- [x] (2026-11-15) Second whole-plan assessment (Assessment-ID
      `EP-11-2-1-whole-plan-2e858de4-20261115T0818Z`, head `2e858de4`)
      returned "not yet complete" with two findings; it accepted the earlier
      `trybuild` rebuttal. Both findings are repaired.
      - F1, the module walk certified two shapes it could not establish. A
        condition applied through a nested `cfg_attr` — which the compiler
        expands recursively — was read as unconditional, and a `#[path]`
        declaration was resolved by default file names, so a file the build
        excludes could be counted and the file the build really loads could be
        missed. The walk now searches a `cfg_attr` recursively for a `cfg`, and
        refuses a `mod` declaration carrying a `#[path]` instead of guessing
        which file the compiler loads. `module_tree/cfg_attr_nested` and
        `module_tree/path_override` are the durable controls. Both were proved
        non-vacuous: with the two behaviours temporarily reverted, each control
        failed with an empty refusal, and the file was restored to a `cmp`-
        identical copy before any further work.
      - F2, M2's durable matrix-drift fixtures were recorded mutations rather
        than committed data. `tests/fixtures/clap_matrix/drifted_rows.rs` now
        holds a sixteen-row table and a seventeen-row duplicate-plus-omission
        table, independent of `CLAP_ERROR_IDS`. The four matrix invariants were
        factored into row-taking functions, so the live matrix and both
        fixtures run the same checks; the duplicate table passes the length
        check and only the uniqueness check catches it.
      - Documentation: the v0.11.0 migration guide gains §9 and an impact row
        for `CLAP_ERROR_IDS` and `ClapErrorTranslation`; the developers' guide
        gains a subsection on the CLI suite's fixture build and lock, plus the
        two new refusals in its troubleshooting table; the repository layout
        lists the `clap_error_matrix` and `clap_error_cli` targets.
      - Compile-time/UI check: `tests/ui/clap_error_translation_non_exhaustive.rs`
        pins the crate's own `#[non_exhaustive]` contract — a downstream match
        without a wildcard must fail with E0004 — so the check is satisfied by
        a contract this change introduces, not by compiling unrelated code.

- [x] (2026-11-15) Third whole-plan assessment (Assessment-ID
      `EP-11-2-1-whole-plan-99f06955-20261115T1035Z`, head `99f06955`)
      returned "not yet complete" with one finding against the gate and three
      saved documentation checks. All four are repaired.
      - F3, the walk assumed the crate root. It started at `lib.rs` and took
        the source root from `<package>/src`, so a package that sets
        `[lib] path` could be counted from an unused `src/lib.rs` decoy beside
        the file Cargo really compiles. `support/clap_publication/library.rs`
        now selects the crate root `cargo metadata` reports for the unique
        library target, and refuses a package with none or with more than one
        rather than guessing. The walk treats that path as the crate root by
        comparison rather than by file name, so modules sitting beside it are
        followed. `module_tree/custom_library_root` pairs a `lib/entry.rs` root
        holding three variants with an unused seventeen-variant `src/lib.rs`;
        `targets/` holds three `cargo metadata` target lists, so root
        selection and both refusals are proved against the shape metadata
        emits. The count control was proved non-vacuous: with root recognition
        temporarily restored to the `lib.rs` name, it failed with the refusal
        naming `kind.rs`, and the file was restored before further work.
      - Documentation: the v0.11.0 migration guide's §9 now names the fourteen
        kinds that ship translated en-US text, the four identifiers that keep
        their earlier spelling, and the derived-identifier step that precedes
        the stock-text fallback. The repository layout gains the
        `clap_error_translations` target and its run command, and the
        developers' guide gains the same command, the suite's contract, the
        reported-crate-root rule, and the new fixtures.
      - Compile-time check: `tests/ui/clap_error_matrix_length.rs` asserts
        `CLAP_ERROR_IDS` against a drifted total of eighteen, so the constant
        comparison the matrix suite depends on is observed failing as `E0080`
        instead of resting on a recorded mutation.

- [x] (2026-11-15) Fourth whole-plan assessment (Assessment-ID
      `EP-11-2-1-whole-plan-4a5a82e2-20261115T1012Z`, head `4a5a82e2`)
      returned "not yet complete" with one finding against the gate and one
      recorded-evidence gap. Both are repaired.
      - F4, the count was not bound to the exported inventory. A tree holding
        an ordinary file-level `decoy.rs` with the reviewed total and an inline
        `pub mod error { pub enum ErrorKind { … } }` with a different total was
        counted from the decoy and passed: the file-level scan cannot bind a
        nested declaration to the enum the crate exports, so a compiled decoy
        beside it makes the number describe the wrong type. The new
        `support/clap_publication/audit.rs` — extracted from `source.rs`, which
        had seven lines of headroom under the 400-line cap — now owns the
        attribute and declaration-shape refusals and adds
        `refuse_nested_error_kinds`, which refuses an `ErrorKind` declared
        inside a non-conditional inline module at any depth and skips a
        presence-conditional module the compiler may never compile. The real
        package is unaffected: `clap_builder` 4.6.7 declares its single
        `ErrorKind` at file level in `src/error/kind.rs`.
        `fixtures/clap_publication/module_tree/nested_definition/` pairs a
        compiled seventeen-variant `decoy.rs` with an inline eighteen-variant
        inventory, exactly the counterexample, and `nested_definition_is_refused`
        requires the refusal. It was proved non-vacuous: with the refusal call
        removed and its import kept live so the failure was the intended one,
        the control failed with an empty refusal message, and the line was
        restored before further work.
      - V4 gap, generator acceptance and classification were claimed but not
        recorded. `support/clap_publication/classes.rs` is a `rstest` table
        that asserts, on every run, how each declaration shape the gate can
        meet is classified: unit, tuple, struct, doc-commented, explicitly
        discriminated, reordered, and empty enums are counted; `cfg`-gated and
        `cfg_attr`-gated variants, a nested module, malformed source, duplicate
        declarations, and a file declaring no `ErrorKind` are refused with a
        named reason. Deterministic witnesses replace the drawn-sample record
        the assessor offered as an alternative.
      - Documentation: the design's §6.1.1, ADR-0033 item 6, and the
        developers' guide's module split, contract, fixtures, and
        troubleshooting row all state the nested-declaration refusal. The
        decision log records that the crate root Cargo reports supersedes the
        plan's `manifest_path` wording, and why the nested shape is refused
        rather than counted.

- [x] (2026-11-15) Fifth whole-plan assessment (Assessment-ID
      `EP-11-2-1-whole-plan-0669051f-20261115T1334Z`, head `0669051f`)
      returned "not yet complete" with one finding and two evidence
      corrections. All three are repaired.
      - F5, a conditional inline module was exempted from the nested-declaration
        refusal. The round-4 rule skipped a module whose presence was
        conditional, on the reasoning that its contents are not compiled — but
        a condition can hold, and `#[cfg(all())]` always does. A file-level
        decoy with the reviewed total beside
        `#[cfg(all())] pub mod error { pub enum ErrorKind { … } }` was therefore
        counted from the decoy and passed. The exemption is removed:
        `nested_error_kind` now searches every inline module, conditional or
        not, because the condition decides what the compiler sees and the gate
        cannot decide the condition. Two fixtures isolate the shapes —
        `module_tree/conditional_nested_definition` with `#[cfg(all())]` and
        `module_tree/cfg_attr_nested_definition` with
        `#[cfg_attr(all(), cfg(all()))]` — and
        `conditional_nested_definition_is_refused` and
        `cfg_attr_nested_definition_is_refused` require the refusal. Both were
        proved non-vacuous by restoring the exemption: the two controls failed
        with an empty refusal, and both new class cases failed with the
        no-declaration message, which is the gate accepting the decoy's count.
        The file was restored to a `cmp`-identical copy before further work.
      - The round-4 V4 record described the classification table imprecisely:
        it said "nested `cfg_attr`" for what was a plain `cfg_attr`-gated
        variant. The table now carries both a `cfg_attr`-gated variant and a
        `cfg_attr`-gated inline module, so the record names exactly what is
        tested, and the table stands at fifteen cases.
      - The Outcomes section still described the M3-era tree `529721bb` and said
        no feature code existed. It now describes this head, the five
        assessment rounds and the rules each removed, and the two delivery
        blockers; the M0 narrative is retained in past tense as the record it
        was written from.

- [x] (2026-11-15) Hosted `Lint` named a finding in this branch's own code, and
      the coverage gate was split so no single function carries it.
      - Hosted run `43721577802` on `dc10130f` failed step 21, `Lint`, with one
        `bumpy-road-function` error and no other: "Multiple clusters of nested
        conditional logic in
        `resolved_clap_builder_inventory_matches_the_reviewed_total`"
        (`ortho_config/tests/clap_error_coverage.rs:31`). The earlier run on
        `0669051f` had named seven `origin/main` files instead, so the rolling
        suite changed between the two runs and this finding is current. A
        function that is a straight line of `?` calls has no `if` or `match`,
        so the clusters are the `?` operators the rule scores as conditional
        logic.
      - The test now delegates to `verified_inventory`, `verified_metadata`, and
        `verified_lock`, one stage per published step. Each function holds a
        single unbroken run of `?` calls, which is at most one cluster, and the
        published order is visible in the names. Behaviour is unchanged: the
        focused target passes 47 of 47, and the gate still refuses on the same
        checks in the same order.
      - A local green Whitaker run does not clear this class of finding. The
        installed suite is older than the rolling one hosted CI installs, so
        only a hosted run can confirm the repair.

- [x] (2026-11-15) The branch was merged up to main so the inherited rolling
      lint finding is answered by upstream's own refactor.
      - The dispatched run `43740038649` on `f891f86b` failed `Lint` with seven
        `ortho_config_macros/src/derive/parse/` files, roughly forty minutes
        after the pull-request run `43732128431` passed the same step on the
        same head. The branch has no commit that touches those files; they were
        inherited verbatim from base `f086edc9`.
      - Main had already answered that finding: `1f4a5775` (#698) refactors the
        functions the tip suite flags as bumpy roads, and it lands in exactly
        those seven files. Duplicating that work here would conflict with main
        at the next integration, so the branch takes main's version instead.
      - `eadd38c3` merges main `2117f1a3` into the branch. The only textual
        conflict was `docs/v0-11-0-migration-guide.md`, where both sides
        appended sections: main's Figment-Jail section stays at 8, this
        branch's clap sections become 9 and 10, and main's injected-environment
        section becomes 11, so the guide has no numbering gap. The "Two areas"
        lead-in main left above three bullets is corrected to "Three areas".
      - The merge was audited rather than assumed. All seventy-five paths main
        changed and this branch did not are byte-identical to main at the merge
        commit; every deletion against main in a branch-touched file maps to a
        branch change (a reworded paragraph, a superseded design paragraph, a
        renumbered heading, or the localizer re-export list); and the
        repeated-block scan found only a closing-brace window that a second
        `impl` block explains.

- [x] (2026-11-15) The gate run found a defect in the lock test's budget, and
      the branch was merged up to a second main tip.
      - The nine gates ran on frozen `664a1e84`. Seven passed. `make boundary`
        failed thirteen of forty-four contracts, every one a nested-Cargo
        deadline or allowance kill with no assertion failure. `make test`
        aborted at `ortho_config --test clap_error_cli`, five cases passing and
        `a_held_build_lock_blocks_a_second_acquisition` failing.
      - That failure is a real defect in the test rather than in the product.
        The contention test acquired the lock under `FIXTURE_RUN_DEADLINE`
        (30 s), but the thread it competes with is the real fixture build,
        which holds the lock for the whole build budget; under load the wait
        legitimately outlived 30 s. The helper's message made the report
        worse by printing `FIXTURE_BUILD_DEADLINE` whatever budget the caller
        set, so a 200 millisecond caller was told a 600 second budget had
        elapsed.
      - `8e736c94` gives `acquire` the instant the caller started counting
        from plus its budget, reports that budget verbatim, and moves the
        contention test's first acquisition onto `FIXTURE_BUILD_DEADLINE`.
        The assertion now requires the message to name `200ms`, so a budget
        that stops matching its message fails the test rather than passing on
        its prose prefix alone.
      - Main moved again while the gates ran: `934c4c99` (#696) stops
        ortho-config's own tests changing process-wide state, deprecates the
        helpers that did, and adds a migration-guide section. `f5431ad5`
        merges it. The one textual conflict is again
        `docs/v0-11-0-migration-guide.md`, where both sides inserted sections
        before "Load with one injected environment": main's new section is 9,
        this branch's clap sections become 10 and 11, and the shared closing
        section becomes 12. The table gains main's process-mutating row after
        the clap rows, so its order matches the sections, and its "see §N"
        references and the narrative cross reference follow the new numbers.
      - A focused `cargo test -p ortho_config --test clap_error_cli` on the
        pre-merge tree failed all six cases, but not on any assertion: the
        nested fixture build exceeded its own 600 second command deadline
        while queued behind roughly 145 compile requests from other
        worktrees, after an outer build that itself took eighteen minutes.
        The fixture directory held no binary afterwards, so no test body ran.
        This is host saturation of the shared admission pool, which the
        repository's guidance says to expect and not to treat as a slow
        gate's verdict.
- [x] (2026-11-15) Main published v0.11.0 while the gates ran, so the
      branch's notes were re-versioned and the merge was redone.
      - `origin/main` moved to `b1ee6974`: `239f53cd` prepares and tags
        v0.11.0, `ed09e7ef` bumps `toml`, and `b1ee6974` is #625. The remote
        tag `v0.11.0` points at `239f53cd`, whose `CHANGELOG.md` turns
        `## Unreleased` into `## [0.11.0] - 2026-11-15`. That release does not
        contain this branch.
      - A plain merge would therefore have placed this branch's two clap
        sections inside the published 0.11.0 block, and left its clap
        migration sections inside the shipped
        `docs/v0-11-0-migration-guide.md`. Both would have claimed behaviour
        v0.11.0 does not have.
      - `6761e1ab` merges `b1ee6974`. The changelog's clap sections move to a
        fresh `## Unreleased`; the released guide returns to main's text and
        keeps only this branch's "Two areas" to "Three areas" correction; the
        clap sections become `docs/v0-12-0-migration-guide.md`, describing
        v0.11.0 to v0.12.0 and indexed from `docs/contents.md` and the user's
        guide's upgrade list.
      - The merge also collided ADR numbers. Main's #625 added
        `adr-0022-verify-the-coverage-target-root.md`; this branch's gate ADR
        was 0022. Main's is published, so the gate becomes
        `adr-0023-pre-publication-clap-coverage-gate.md`, and the workspace
        manifest, the design, the developers' guide, both migration guides,
        `docs/contents.md`, and the five test-support module headers follow it.
        Progress above keeps its own historical mentions of 0022, because
        they record what happened before the release.
      - The gate run on `a70764ad` reached its seventh gate. Formatting,
        typecheck, lint, and the workflow contracts passed; `make boundary`
        failed nineteen of forty-four contracts, all of them nested-Cargo
        deadline or allowance kills, and `ortho_l10n/tests/` is byte-identical
        to main. The run was stopped once the release made the candidate
        stale rather than spending the remaining gates on it.

- [x] (2026-11-16) Review `5912818894` raised seven inline findings on
      `f891f86b` and was left in `CHANGES_REQUESTED` without dispositions.
      Each was verified against the source before repair; all seven are
      addressed in one candidate.
      - **The demo README named the wrong override.** It said the catalogue
        overrides `clap-error-missing-subcommand` and described "missing
        subcommands", but `examples/hello_world/locales/en-US/messages.ftl`
        overrides `clap-error-missing-argument` and
        `clap-error-invalid-subcommand`, and an unknown subcommand is what
        reaches the second. The paragraph now names those two keys and says
        which path exercises each.
      - **The build-lock regression test contended on the suite's shared
        lock.** A sibling case may hold that lock for its whole 600-second
        build budget, so the test's 200-millisecond expectation depended on
        another process. `fixture_build_lock::acquire_at` takes the path, and
        the test stages its own lock file in a `TempDir`.
      - **A failing assertion could leave the lock holder blocked.** The
        holder waited on a channel the test signal after the assertion, so a
        regression panicked with the holder still in `recv` and the scope
        never joined. The attempt now resolves before the release is sent.
      - **Nine near-identical refusal tests** became one `#[rstest]` table on
        `module_tree_is_refused`, each case keeping its own fixture and its own
        expected refusal text.
      - **A symlink alias was read as a second declaration.** The inventory
        filtered on the `.rs` extension alone, so `alias.rs` pointing at
        `error.rs` was parsed twice and refused as a duplicate definition. It
        now requires `file_type.is_file()`, and a unix-only control stages the
        alias at test time because a committed symlink does not survive a
        Windows checkout.
      - **`ValueValidation` dropped the parser's rejection reason.** `clap`
        keeps it on the error's `std::error::Error::source`, so the pipeline
        now supplies it as `reason` and the en-US message renders it.
      - **`ArgumentConflict` misdescribed a repeated flag.** A flag supplied
        twice and two distinct conflicting arguments are the same `ErrorKind`
        and differ only in whether the offending argument is also the prior
        one. The pipeline now supplies `prior` and `conflict_kind`, and the
        message selects on the latter, so a repeat reports "cannot be used
        multiple times" and a collision names both arguments.
      - The fixture gained `--debug`, `--trace` and a `--count` value parser
        whose error carries a reason, and three end-to-end cases assert the
        translated text in the child process, including that a repeated flag
        does not mention a collision and vice versa. A unit case asserts both
        select branches directly, and the snapshot recorded the two intended
        message changes; no other snapshot line moved.
      - The four focused targets pass: `clap_error_cli` (9), the rendering and
        translation suite (48), `clap_error_coverage` (24), and
        `clap_error_matrix` (25).

- [x] (2026-11-16) The nine commit gates pass in one sequential run on frozen
      candidate `a0ba5f1b`, with the head and change set identical at the start
      and end of the run.
      - `make check-fmt` (106 files unchanged), `make typecheck` (19 s), and
        `make lint` (221 s: rustdoc, Clippy, Whitaker, then `interrogate` at
        100.0%, 1044/1044 items).
      - `make docstring-coverage` (100.0%, run separately so a Whitaker abort
        cannot mask it) and `make boundary` (44 passed, 0 failed, 10 ignored in
        297 s). This is the first standalone `make boundary` pass after the
        earlier deadline reds, and it confirms they were host load rather than
        code.
      - `make test-workflow-contracts` (729 passed, 1 skipped) and `make test`
        (2781 passed, 0 failed, 44 ignored across 118 `test result:` lines,
        then 128 passed and 5 skipped under pytest; 2170 s in total).
      - `make markdownlint` (0 issues; the spelling gate clean and `typos.toml`
        unchanged) and `make nixie` (all diagrams validated).
      - This round's own cases are inside that run:
        `a_held_build_lock_blocks_a_second_acquisition`, the three
        `translated_context` cases, `symlink_alias_is_counted_once`, all nine
        `module_tree_is_refused` cases, and
        `argument_conflict_message_names_the_conflict_shape`.
      - Compile admission queued several compiles during the run. A queued
        build is not a failure, and no gate was duplicated or retried.
- [x] (2026-11-16) Hosted CI on the published head `6d421d5f` is fully green,
      and the dispatch-only publish check no longer fails.
      - Pull-request run `43792388534`: all eight jobs succeeded, with the Linux
        job's `Lint` (21) green so `Workflow contract tests` (23), both
        coverage steps (29, 31), `Verify the Linux coverage target root` (34)
        and `Merge coverage results` (35) ran rather than being skipped.
      - `workflow_dispatch` run `43796595772` on the same commit exercises the
        job's `Publish dry run` step, which a pull-request run skips by
        condition: step 38 is green on `build-test (linux)` and step 37 on
        `build-test (windows)`. The release-ordering failure seen on
        `f891f86b` in run `43740038649` is not reproducible here.
      - The seven review threads of `5912818894` each have a disposition reply
        on this head, and the ExecPlan records the repairs those replies name.

- [x] (2026-11-16) The whole-plan assessment of `5ab1e7e9` returned "not yet
      complete" and named two source shapes that still let the walk accept a
      decoy count, plus this document's stale status line. All three are
      repaired; the repair candidate is what the gate run below measures.
      - **Item-level macros could declare the inventory after the parse.**
        `syn` reads `include!("inventory.inc")` as one item and Rust splices
        its contents afterwards, so a crate could compile a seventeen-variant
        decoy beside an eighteen-variant included inventory. `audit` now
        refuses every item-level invocation it cannot expand, and proves the
        expansion only for a `macro_rules!` this file defines: the
        transcription is walked for the identifier `ErrorKind` and for the
        macro names it invokes, and the call's own arguments are scanned with
        it. `compile_error!` stays allowed because it declares no item.
      - **A declared module file staged as a symlink was skipped silently.**
        The walk reads regular `.rs` files only, which is what keeps an alias
        of the declaring module from being counted twice, but the same filter
        let `mod error;` resolve to nothing at all. An empty candidate set is
        now refused rather than accepted, so the compiler's file cannot be
        one the gate never parsed.
      - The new `module_tree/macro_generated_definition/` fixture compiles a
        decoy and an included inventory; four cases in `classes` pin the
        refusal and the two shapes that must still pass, and `controls` gains
        the fixture case. The two staged symlink trees moved to a `symlinks`
        module whose second test stages the reachable symlink, keeps the alias
        control beside it, and requires the new refusal text.
      - Focused evidence: `cargo test -p ortho_config --test
        clap_error_coverage` reports 54 passed and 0 failed, and
        `cargo clippy -p ortho_config --tests --all-features -- -D warnings`
        is clean. Non-vacuity was proved twice: removing the macro refusal
        fails the two invocation cases and the fixture case, and removing the
        empty-set refusal fails the reachable-symlink control while the alias
        control still passes. Both probes were reversed byte-identically.
      - Documentation follows the behaviour: the developers' guide describes
        the item-macro and module-file refusals and the new fixture, design
        §6.1.1 records both shapes, and ADR-0033's negative-control paragraph
        names the new controls.
      - The nine commit gates pass in one sequential run on this repair
        candidate, each started once and none retried.
        - `make check-fmt` (106 files unchanged) and `make typecheck` (5 m 22 s
          to a finished dev profile) passed first.
        - `make lint` passed on a second attempt: rustdoc, Clippy, then
          Whitaker, which refused a three-branch `if let` chain in
          `local_macro_bodies` under `conditional_max_n_branches`. Extracting
          `macro_rules_definition` and folding with `filter_map`/`extend`
          cleared it; the rerun reached `interrogate` at 100.0% (1044/1044).
        - `make docstring-coverage` (100.0%, run separately) and `make
          boundary` (44 passed, 0 failed, 10 ignored in 190 s).
        - `make test-workflow-contracts` (729 passed, 1 skipped) and `make
          test` (118 `test result:` lines with no failure, then 128 passed and
          5 skipped under pytest) passed.
        - `make markdownlint` then failed on the spelling gate over one new
          word in the developers' guide, which the -ize convention corrected,
          and the rerun was clean with `typos.toml` unchanged; `make nixie`
          validated every diagram.
      - This entry is the only change made after that run. It is prose, and no
        code gate reads this document, so the code gates transfer on content
        identity while the Markdown gates were rerun on the committed
        candidate.

- [x] (2026-11-16) Hosted checks on the repair head `18c53fdd` were green
      except CodeScene, whose single finding was this branch's own. Run
      `43813202184` passed all eight CI jobs, and the dispatch run
      `43815862535` exercised `Publish dry run` green on both legs. CodeScene's
      PR check failed `audit.rs` with Bumpy Road Ahead and Complex Method on
      `invoked_macro_names`.
      - That function walked the rendered tokens with a peekable character
        iterator and a nested loop to find an identifier followed by `!`.
        Splitting on `!` and keeping the last whitespace-delimited word before
        each separator answers the same question without the nesting, and a
        bare identifier is the only word a macro name can be.
      - `cargo test -p ortho_config --test clap_error_coverage` still reports
        54 passed, and a local `cs review` of the file scores 10.0 where the
        PR check had failed it. The nine gates were rerun in full on the
        repaired content: formatting, typecheck, lint (rustdoc, Clippy,
        Whitaker, `interrogate` 100.0%), docstring coverage, `boundary` (44
        passed, 0 failed, 10 ignored), the workflow contracts (729 passed, 1
        skipped), `make test` (118 `test result:` lines, then 128 pytest
        passed and 5 skipped), `markdownlint` and `nixie`.
      - Hosted run `43823049487` on the repaired head is fully green,
        CodeScene included. This entry is again the only change after that
        run, so the same transfer applies.

- [x] (2026-11-19) Replay onto `origin/main` and a third ADR renumber. Main
      released v0.11.0 and, separately, published
      `adr-0023-explicit-structured-output-declarations.md`, so the numbering
      this branch adopted on 2026-11-15 collided again.
      - `origin/main` is `0dbd7bd7`, and the branch's commits were replayed
        with Git's text merge: `merge.weave.driver` was overridden to
        `git merge-file --zdiff3` for the operation, as the estate baseline
        directs for an unattended rebase of a long-lived branch. The three
        "Merge main into the clap error matrix branch" commits were dropped,
        because a rebase replays no merges.
      - The merge that carried the v0.11.0 re-version, `6761e1ab`, was one of
        those dropped merges, so its resolution was rebuilt as ordinary
        commits. The clap entries return to a `## Unreleased` section above
        main's `## [0.11.0] - 2026-11-15`; the released
        `docs/v0-11-0-migration-guide.md` returns to main's text with only its
        own "Two areas … three bullets" miscount corrected to "Three"; the
        clap sections become `docs/v0-12-0-migration-guide.md` again; and
        `docs/contents.md` and the users' guide's upgrade list index it.
      - The gate ADR moves to
        `adr-0024-pre-publication-clap-coverage-gate.md`, with its heading and
        every inbound reference renumbered in the same commit: the design,
        `docs/contents.md`, the developers' guide, both migration guides, the
        `CHANGELOG`, the `ortho_config` manifest comment, the gate and fixture
        module docs, and this plan. Main's ADR-0022 (coverage target root) and
        ADR-0023 (structured output) keep their numbers, so the sweep was by
        exact filename and by the documents that name the gate, not by number
        alone.

- [x] (2026-11-19) Every gate passes on frozen candidate `02c37347`, the head
      and change set identical at the start and end of the run.
      - `make check-fmt` (113 files unchanged), `make typecheck` (10 m 44 s),
        and `make lint` (rustdoc, Clippy, then Whitaker, finishing at
        100.0% `interrogate`, 1044/1044 items).
      - `make docstring-coverage` (100.0%, 1044/1044) run separately so a
        Whitaker abort cannot mask it, `make markdownlint` (0 issues; the
        spelling gate clean and `typos.toml` unchanged), and `make nixie` (all
        diagrams validated).
      - `make test-workflow-contracts` (729 passed, 1 skipped) and `make test`
        (exit 0). Inside that run the boundary target reports 44 passed, 0
        failed, and 10 ignored in 481 s, and the Python phase 128 passed and 5
        skipped.
      - A standalone `make boundary` taken first on this candidate went red:
        ten failures, every one an
        `exceeded the N second deadline` kill with
        `Blocking waiting for file lock on package cache` in the same log and
        no rustc or assertion diagnostic anywhere. The same target then
        passed inside `make test` once the host's compile queue drained, which
        attributes the red to host saturation rather than to this change; the
        failed log is kept at
        `/tmp/boundary-saturation-02c37347-ortho-config-11-2-1.out`.

- [x] (2026-11-19) Hosted checks are green on the published head `4908409f`.
      Run `44603476091` passed on attempt 2: all eight CI jobs (`build-test`
      on Linux and Windows, both advisory Clippy legs, the MSRV build, and the
      three packaging dry runs), `CodeScene Code Health Review`, and
      `Gecko Security Review`.
      - Attempt 1 failed only `build-test (windows)`. Nextest's
        `nested-cargo-builds` setup script reached its 900 s allowance
        (`TERMINATING [>900.000s]`, `error: setup script failed`, exit 105)
        with `0/3097` tests run, so no test failed and the run never reached
        the suite. The same job passed on a bounded rerun with
        `SETUP PASS [715.915s]`, then `[281.249s]` for the second invocation.
      - The warm-up was near the boundary on both attempts: it was compiling
        `boundary` when the timer fired at 897 s on attempt 1, and finished
        at 716 s on attempt 2, against `SETUP PASS [636.929s]` and
        `[271.610s]` on PR #710's green run. That attributes the red to
        runner speed rather than to a larger warm-up or a defect, since this
        change adds no binary to the setup script's list; the two new
        `tests/ui/clap_error_*.rs` fixtures are compiled by the already-listed
        `compile_fail` binary.

- [x] (2026-11-19) Sixth whole-plan assessment (Assessment-ID
      `EP-11-2-1-whole-plan-4908409f-20261119T2057Z`, head `4908409f`)
      returned "not yet complete" with two fail-closed gaps in the source walk.
      Both are repaired, each with a control that fails without its fix.
      - **An unresolved nested macro was trusted.**
        `transcription_is_clean` accepted an invoked name the file does not
        define, on the argument that the macro "only receives tokens the
        transcription supplied". A wrapper defeats that argument: its
        transcription is `include!("inventory.inc")`, which spells no
        `ErrorKind`, so the seventeen-variant decoy beside it was counted while
        the included file declared eighteen. A nested name must now resolve to
        a transcription in the file or be in `INERT_NESTED_MACROS`, the
        standard macros that expand only to an expression, statement, or
        literal.
      - **A conditional module was skipped before its file was resolved.** Any
        `mod` carrying a presence condition was passed over, so
        `#[cfg(all())] mod error;` with a symlinked `error.rs` hid an inventory
        behind a condition that always holds. A conditional declaration whose
        default file names resolve to nothing is now refused; one that resolves
        is still not certified.
      - Controls: `module_tree/macro_wrapped_include/` stages the wrapper, the
        decoy, and the included inventory and joins the `module_tree_is_refused`
        cases; `conditional_symlinked_module_file_is_refused` stages the
        conditional symlink in a temporary directory beside the existing alias
        control.
      - Non-vacuity was probed by reverting each guard in turn and restoring it
        byte-identically (`cmp` clean): without the nested refusal the wrapper
        case fails with an empty message, and without the resolution check the
        conditional symlink case does the same.
      - The resolved `clap_builder` 4.6.7 inventory still counts 17 and the
        whole `clap_error_coverage` target passes (56 tests), so the stricter
        nested rule rejects none of that crate's real transcriptions.
      - Documentation follows the behaviour: design §6.1.1 records both
        refusals, and ADR-0027's negative-control paragraph names both controls.

- [x] (2026-11-20) Certifying that repair took two structural corrections,
      and the standalone `make boundary` certificate was attempted but
      destroyed by compile-admission saturation.
      - Clippy's `excessive_nesting` refused the conditional branch added
        inside `visit_items`. The walk now hands one declaration at a time to
        `visit_module`, and `skip_conditional_module` leaves an inline module
        alone without a nested `if`.
      - Whitaker's `module-max-lines` then measured `audit.rs` at 413 lines
        against the repository's 400-line cap. The item-macro refusals moved
        unchanged into `support/clap_publication/macros.rs`: `audit.rs` keeps
        the attribute and declaration-shape refusals at 166 lines and the new
        module holds 264. `source.rs` imports `refuse_item_macros` from
        `super::macros`, and `mod.rs`'s module map names it.
      - `make check-fmt`, `make typecheck`, `make lint` (Clippy, Whitaker, and
        `docstring-coverage` at 100%), `make test-workflow-contracts`
        (729 passed, 1 skipped), `make markdownlint` and `make nixie` passed on
        the repair.
      - `make boundary` finished 32 passed and 12 failed in 908.50 s, and every
        failure came from the contract's single 900 second shared allowance
        rather than from an assertion: nested consumer builds exceeded 440 s
        once and 298 s six times, two consumer tests were reduced to a 4 s and
        a 3 s remainder of that allowance, and the rest reported the allowance
        already exhausted while waiting for a sibling invocation. The log
        carries `[build-limits] ... waiting for a compile slot`, and
        `build-limits-status` read `capacity 4, held 4, healthy` with 140-226
        queued compiler groups from other agents' repositories, so the
        allowance was spent queueing. The gate is re-run once admission is
        available; it exercises `ortho_l10n`'s runtime boundary, which this
        change does not touch.

- [x] (2026-11-20) Seventh whole-plan assessment (Assessment-ID
      `EP-11-2-1-whole-plan-b3b9d21f-20261120T0136Z`, head `b3b9d21f`)
      returned "not yet complete" with two fail-closed gaps, both repaired in
      this candidate, each with a control that fails without its fix.
      - **A local macro definition was read as the standard macro of its
        name.** The inert lists were consulted by name before the declaring
        file's own `macro_rules!` scope, so a locally defined `assert_eq!` or
        `compile_error!` whose transcription splices `include!` was trusted as
        the standard macro. Rust lets a local definition shadow a prelude or
        `std` macro, so resolution now comes first and the lists decide only
        names the file leaves to the prelude; a nested invocation resolves the
        same way.
      - **A conditional module was skipped rather than inspected.** The walk
        passed over any conditional `mod`, so a `mod inventory;` nested inside
        a conditional inline module whose file is a symlink was never resolved
        and never refused. The walk now carries two certifications: a file
        reached through any conditional hop is *inspected*, so its
        declarations are still audited and an unreadable declared file still
        fails closed, but it may not supply the count.
      - Controls: `module_tree/shadowed_inert_macro/` and
        `module_tree/shadowed_item_macro/` stage the two shadowing shapes and
        join the `module_tree_is_refused` cases;
        `conditional_inline_module_hop_is_still_resolved` stages the
        conditional nesting in a temporary directory beside the existing
        conditional-symlink control.
      - Non-vacuity was probed by reverting each guard in turn and restoring it
        byte-identically (`cmp` clean): without the resolution order both
        shadowing cases fail with an empty message, and without the inspection
        mode the conditional-hop case does the same.
      - Whitaker's 400-line cap forced a split: the walk moved to
        `support/clap_publication/reachability.rs`, leaving `source.rs` to
        locate, enumerate, and count; `mod.rs`'s module map names the new
        module.
      - The resolved `clap_builder` 4.6.7 inventory still counts 17 and the
        `clap_error_coverage` target passes 59 tests, so the stricter rules
        reject none of that crate's real source.
      - Design §6.1.1 and ADR-0027's negative-control paragraph record both
        refusals.

- [x] (2026-11-20) The `2522013d` repair carries a full local certificate.
      A standalone `make boundary` attempt taken earlier in the round was
      destroyed by compile-admission saturation and is superseded by the green
      boundary run inside `make test`.
      - `make fmt`, then `make check-fmt` (113 files unchanged),
        `make typecheck`, and `make lint` (rustdoc, Clippy, then Whitaker,
        finishing at 100.0% `interrogate`, 1044/1044 items).
      - `make markdownlint` (0 issues; the spelling gate clean and
        `typos.toml` unchanged), `make nixie`, and
        `make test-workflow-contracts` (729 passed, 1 skipped).
      - `make test` exited 0. Inside that run the boundary target reports
        44 passed, 0 failed, and 10 ignored in 346.98 s, and the Python phase
        128 passed and 5 skipped.
      - The focused `clap_error_coverage` target passed 59 tests in 48.64 s,
        including `resolved_clap_builder_inventory_matches_the_reviewed_total`,
        so the stricter walk still counts the real `clap_builder` 4.6.7
        inventory as 17.
      - The standalone `make boundary` attempt reported 35 passed, 9 failed,
        and 10 ignored in 905.20 s, and every failure is an allowance kill
        rather than an assertion: six `cargo package` invocations exceeded the
        309 second deadline, one `cargo test` was reduced to a 4 second
        remainder, one reported the 900 second shared allowance exhausted
        while waiting for a sibling, and `concurrent_runs_are_serialized`
        timed out waiting for its first probe to start. The log carries
        `[build-limits] ... waiting for a compile slot`, and
        `build-limits-status` read `capacity 4, held 4, healthy` with dozens
        of queued compiler groups and a load average of 27-31 on 24 cores. The
        same target passed inside `make test` once the queue drained, which
        attributes the red to saturation rather than to this change; the log
        is kept at
        `/tmp/boundary-saturation-2522013d-ortho-config-11-2-1.out`.
      - Hosted checks on `2522013d` began in run `44688245553` and were
        cancelled when the next push superseded them; the hosted result is
        recorded below against the record head `b7db4156`.

- [x] (2026-11-20) Hosted checks are green on the published head `b7db4156`.
      Run `44688740305` passed every job on the pull-request lane: both
      `build-test` legs, both advisory Clippy legs, the MSRV build, and the
      three packaging dry runs.
      - The dispatch-only `Publish dry run` is red on the code head. Both
        `build-test` legs failed at that step, and on Linux `cargo package`
        refused to verify `cargo-orthohelp`'s tarball: the registry's
        `ortho_config` has no
        `agent_context::{ExitClass, OutputContract, StdoutPurpose}`.
      - The cause is release ordering inherited from main, not this change.
        Main's `ef46b48d` (#661, 7.2.3, 2026-11-16 19:07 UTC) introduced
        those imports in `cargo-orthohelp`; every file that names them is
        byte-identical to `origin/main`, and the published `ortho_config`
        0.11.0 source carries none of the three types. The last green dry run,
        on `6d421d5f` at 03:41 UTC the same day, predates that commit.
      - The step is `workflow_dispatch`-gated, so the pull-request lane skips
        it and this PR's green does not depend on it. It clears when an
        `ortho_config` carrying 7.2.3 is published before `cargo-orthohelp`;
        issue #414 tracks an earlier instance of the same class.

- [x] (2026-11-20) The hosted CodeScene check's one advisory finding is
      repaired by decomposition, not suppression. The check flagged code
      duplication in `symlinks.rs` (code health 9.39): the three refusal
      controls staged the same decoy, hidden inventory and symlink. A single
      `refusal_for_hidden_inventory` helper now stages that shape and returns
      the refusal message, so each control states only its crate root, its
      symlinked module file, and the message it requires. `cs review` scores
      the file 10.0 with no findings, and `cs delta origin/main` reports no
      issues in the checked changes.

- [x] (2026-11-20) The extraction candidate carries its own certificate and a
      green hosted run. Check-fmt, typecheck, lint, markdownlint, nixie, the
      workflow contracts and `make test` all pass on the tree that became
      `bb0fa4a3`: 122 Rust targets ran with 3202 tests passed and none failed,
      the boundary target was green inside `make test` (44 passed, 0 failed, 10
      ignored in 109.94 s), and the Python suite reported 128 passed, 5
      skipped. A standalone `make boundary` on the same tree was load-blocked
      under compile-admission saturation (34 passed, 10 failed, 10 ignored in
      907.83 s), every failure an allowance kill with no assertion or rustc
      diagnostic, so the boundary certificate is the run inside `make test`.
      Hosted run `44712173544` then passed all eight jobs on `bb0fa4a3`, and
      its `CodeScene Code Health Review (main)` check completes `success`.
- [x] (2026-11-20) The eighth whole-plan assessment found two fail-closed gaps,
      and each is repaired with a control that fails without the repair. Macro
      names now resolve against the definitions textually in scope at each
      call: an item list is walked in source order and a definition enters the
      scope only as it is met, so a later redefinition no longer describes an
      earlier call that the compiler expands with the earlier transcription. A
      call's arguments are audited too, because an item-position parameter
      pastes them into the item list, so `paste! { include!("inventory.inc") }`
      is refused even though neither the transcription nor the argument spells
      `ErrorKind`. The new fixtures are `module_tree/redefined_macro` and
      `module_tree/macro_argument_include`. Each symlink control now stages a
      link whose target is relative to the link's own directory and reads the
      link back before the walk runs: the earlier nested control passed a
      target that resolved from the link's parent, so it left a dangling link
      and proved only that the walk skips symlinks, not that the compiler would
      load a longer inventory. Non-vacuity: pre-collecting the definitions
      fails `redefined_macro` alone while the other fourteen table cases pass,
      dropping the argument audit fails `macro_argument_include` alone, and the
      earlier symlink target shape fails the resolution assertion.

- [x] (2026-11-20) The repair candidate carries the Round-16 certificate and a
      green hosted run. On the frozen tree, check-fmt (113 files unchanged),
      typecheck, lint (rustdoc, Clippy, Whitaker and docstring coverage at
      1044/1044), markdownlint with the spelling gate, nixie, the workflow
      contracts (729 passed, 1 skipped), and the focused coverage test (61
      passed) all pass. `make test` ran 122 targets with 3204 tests passed and
      none failed, its boundary target at 44 passed, 0 failed and 10 ignored in
      381.88 s, and the Python suite at 128 passed and 5 skipped. A standalone
      `make boundary` on the same tree passed with 44 passed, 0 failed and 10
      ignored in 87.68 s, which clears the load-blocked acceptance item.
      Hosted run `44801285905` then passed all eight jobs on `09a82c4e`, and
      its `CodeScene Code Health Review (main)` and `Gecko Security Review`
      checks complete `success`.

- [x] (2026-11-20) The eighth whole-plan assessment's remaining gate finding
      is repaired: an inert macro name is no longer trusted until every route
      that could have bound it is resolved. A `use` item can give an imported
      body the name of a diagnostic-only macro, so `imports.rs` records each
      module's explicit bindings and `as` renames, classifies a glob by reach
      (an internal glob is bounded by the crate-wide macro and import name set
      gathered from every file, an external glob refuses every unresolved
      name), and `CrateScope` extends the same treatment to `#[macro_use]`
      modules and `#[macro_use] extern crate`. Two committed controls fail
      without it: `module_tree/imported_inert_macro` rebinds `compile_error`
      through a `use` item at item level, and
      `module_tree/imported_nested_macro` does the same to `assert_eq` inside a
      transcription. A third, `module_tree/macro_use_inert_macro`, imports a
      plain `macro_rules! compile_error` through `#[macro_use] mod` with no
      `use` item at the call; `rustc --edition=2024 --crate-type=lib` compiles
      that tree, so the spliced eighteen-variant inventory is one the compiler
      really exports. `module_tree/imports_beside_inert_macro` keeps the
      refusal from becoming blanket: an unrelated `use std::fmt::Display` still
      leaves `compile_error!` trusted and counts three variants.
      Non-vacuity, each mutation restored byte-identically: dropping the
      item-level import refusal fails `case_15_imported_inert_macro` alone,
      dropping the nested one fails `case_16_imported_nested_macro` alone, and
      dropping the `#[macro_use]` term fails `case_17_macro_use_inert_macro`
      alone while the other seventeen table cases pass. The real
      `clap_builder` 4.6.7 source carries one `#[macro_use] mod macros;` whose
      names are `crate_version`, `crate_authors`, `crate_description`,
      `crate_name`, `command`, `arg_impl`, `arg`, `debug`, `ok` and `some`,
      none of them on either inert list, so its count stays accepted.
- [x] (2026-11-20) The assessment's second requirement is recorded: mutation
      probes for the three translated-context behaviours. Each probe edited
      `ortho_config/src/localizer/clap_error.rs` in place and was restored
      byte-identically from a copy. Making `insert_conflict_kind` answer
      `conflict` for a repeated flag failed
      `a_repeated_flag_is_reported_as_a_repeat` alone; inserting a fixed
      `prior` argument failed
      `distinct_arguments_report_what_they_conflict_with` alone; and
      suppressing the value parser's source failed
      `a_value_parser_rejection_keeps_its_reason` alone. The other tests in
      that file stayed green in each run. The earlier claim that
      `translated_context.rs` was absent is wrong: `clap_error_cli.rs`
      registers it with
      `#[path = "clap_error_cli/translated_context.rs"]` and it passed in
      `44808729707`.

- [x] (2026-11-20) The Round-17 candidate carries a full local certificate on
      the frozen tree. Check-fmt left 113 files unchanged, typecheck completed
      in 1m33s, and lint passed rustdoc, Clippy, Whitaker and docstring
      coverage (1044/1044, minimum 100.0%). Markdownlint and the spelling gate
      reported no issues, nixie validated every diagram, and the workflow
      contracts ran 729 passed and 1 skipped in 45.22s. The focused coverage
      suite passed 65 tests. `make test` ran 119 targets with 3208 tests passed
      and none failed, its boundary target at 44 passed, 0 failed and 10
      ignored in 73.78s, and the Python suite at 128 passed and 5 skipped. A
      standalone `make boundary` on the same tree passed with 44 passed, 0
      failed and 10 ignored in 21.73s.

- [x] (2026-11-21) The ninth whole-plan assessment found two further
      fail-closed gaps, and each is repaired with a control that fails without
      the repair. Attribute matching is now one recursive search
      (`audit::applies_attribute`) shared by `cfg`, `path` and `macro_use`, so
      `#[cfg_attr(all(), macro_use)]` imports its macros exactly as the direct
      spelling does, a nested `cfg_attr` included; the new fixture
      `module_tree/cfg_attr_macro_use` compiles under
      `rustc --edition=2024 --crate-type=lib` and is refused. A rendered token
      can carry a raw identifier, and `proc-macro2` 1.0.107 prints `r#include`
      with its prefix, so `tokens::macro_name` strips `r#` before resolving the
      name; `module_tree/raw_identifier_include` wraps
      `r#include!("inventory.inc")` in a local `macro_rules! wrapper` and is
      refused. The module-tree controls moved to their own `module_tree`
      submodule so both files stay well inside the 400-line cap, and the
      direct `macro_use_inert_macro` control is retained beside the new
      `cfg_attr` one. Non-vacuity, each mutation restored byte-identically:
      restoring the immediate-path `macro_use` check fails
      `case_18_cfg_attr_macro_use` alone while the other nineteen table cases
      pass, and dropping the prefix strip fails
      `case_19_raw_identifier_include` alone.

- [x] (2026-11-21) The Round-18 candidate carries a full local certificate on
      the frozen tree `94195beb`. Check-fmt left 113 files unchanged, typecheck
      and lint both passed, and lint reported rustdoc, Clippy, Whitaker and
      docstring coverage green (1044/1044, 100.0%). Markdownlint found 0 issues
      in 113 files with the spelling gate clean, nixie validated every diagram,
      and the workflow contracts ran 729 passed and 1 skipped in 43.58s.
      `make test` ran 122 binaries with 3210 tests passed, 0 failed and 44
      ignored in 11m21.63s, its boundary target at 44 passed and 10 ignored in
      131.55s, and the Python suite at 128 passed and 5 skipped. A standalone
      `make boundary` on the same tree passed with 44 passed, 0 failed and 10
      ignored in 40.32s. The first attempt at this certificate failed the
      spelling sub-gate on one `-ise` word form in the design document; a sweep
      for the same class then found five more occurrences across the two new
      support files and the new `cfg_attr` fixture, and one `-our` form in a
      module comment. All were rewritten to their en-GB-oxendict `-ize` and
      `-or` spellings and `make fmt` was re-run before the tree was committed,
      so the certified tree is the committed one.

- [x] (2026-11-21) Hosted state of the Round-18 head `12432bfb`. PR run
      `44840879584` attempt 1 failed `build-test (windows)` in
      `timeout_diagnostic_keeps_bounded_output_and_truncation_evidence`; the
      one bounded `gh run rerun --failed` produced attempt 2, green on all
      eight jobs, which is the whole remedy applied. The dispatch run
      `44842466194` on the same head keeps both Windows coverage steps green
      and fails only `Publish dry run` on both legs (step 38 Linux, step 37
      Windows) with `E0432` for `cargo-orthohelp` against the published
      `ortho_config` 0.11.0 — the pre-existing release-ordering blocker
      recorded as issue #414, not a defect of this candidate. The CodeScene
      code-health check and the Gecko security check both pass on the head.

- [x] (2026-11-21) Round-19 raw-identifier repair of the publication gate. The
      tenth whole-plan assessment
      (`EP-11-2-1-whole-plan-6c6f318c-20261121T0159Z`) reported one finding:
      `macros.rs` stored a `macro_rules!` definition by its rendered spelling
      and looked the call up the same way, so `macro_rules! r#compile_error`
      recorded `r#compile_error` while `compile_error!()` looked up
      `compile_error` and the call was trusted as the prelude macro. Six rustc
      probes established the defect class is wider than reported: `#[r#cfg]`,
      `#[r#path]` and `#[r#macro_use]` all apply as their plain forms (verified
      by gating, redirecting and importing in throwaway copies), `r#ErrorKind`
      declares `ErrorKind` at file level and nested beside a decoy, `mod
      r#helper;` loads `helper.rs`, and `r#note!` and `use …::r#compile_error;`
      both resolve. `r#macro_rules!` is rejected by rustc, so that site needed
      no change. The repair is one normalizer, `tokens::identifier_name`, used
      at every site that records or compares a name: the definition and the
      invocation in `macros.rs`, the `Name` and `Rename` arms in `imports.rs`,
      the attribute-path predicate and the nested-enum test in `audit.rs`, the
      file-level enum comparison in `source.rs`, and both module-name joins in
      `reachability.rs`. The glob root in `imports.rs` deliberately keeps its
      rendered form, with a comment recording why: only `crate`, `self` and
      `super` are classified there and Rust forbids a raw spelling of a path
      keyword, so no other name can become one. Ten committed fixtures carry
      the controls: seven refusals, each naming its own reason
      (`raw_macro_definition`, `raw_cfg_hop`, `raw_path_override`,
      `raw_macro_use`, `raw_import_binding`, `raw_import_name`,
      `raw_nested_definition`), and three accepted trees that keep the repair
      from becoming a blanket rejection of the spelling
      (`raw_file_level_definition`, `raw_macro_invocation`, `raw_inline_hop`).
      Every fixture compiles under `rustc --edition=2024 --crate-type=lib`, and
      each refusal fixture's semantic claim was proved on a throwaway copy: the
      `r#cfg` hop really gates, the `r#path` really redirects to `decoy.rs`,
      and each splice really declares the eighteen-variant inventory.
      Non-vacuity was established per site rather than per file. Nine
      mutations, each reverting exactly one normalization against the committed
      fixtures, all failed the run, and each file was restored byte-identically
      under a SHA-256 check: definition (fails `raw_macro_definition` alone),
      invocation (`raw_macro_invocation`), `use` name arm (`raw_import_name`),
      `use` rename arm (`raw_import_binding`), attribute path (the three
      raw-attribute cases), nested enum (the nested case and the accepted
      control), file-level enum (the accepted control), module-file join
      (accepted control) and inline-directory join (`raw_inline_hop` alone).

- [x] (2026-11-21) Round-19 certificate on the frozen tree. `make fmt`,
      `make check-fmt` (113 files unchanged), `make typecheck`, `make lint`
      (rustdoc, Clippy and Whitaker clean; docstring coverage 1044/1044,
      100.0%), `make markdownlint` (0 issues in 113 files, spelling gate clean
      and `typos.toml` current), `make nixie` (every diagram validated),
      `make test-workflow-contracts` (729 passed, 1 skipped) and `make test`
      (122 binaries, 3220 passed, 0 failed, 44 ignored; the boundary target 44
      passed, 10 ignored; the Python suite 128 passed, 5 skipped) all pass, run
      sequentially and each started once. The focused `clap_error_coverage`
      suite runs 77 tests, up from 59, all passing.

- [x] (2026-11-21) Round-19 record reflow. The Round-19 Progress entries were
      first written as one task-list item holding three paragraphs, and the
      blank line before the third made its six-space continuation an *indented*
      code block. That became the document's first code block, so MD046's
      `consistent` style bound the five fenced blocks to the indented style and
      the gate reported five errors. A bisect proved the Progress insertion was
      the cause: removing it left zero MD046 errors, and the file was restored
      byte-identically afterwards. The entry is now two single-paragraph
      bullets, which is how every other Progress entry is written. The spelling
      sub-gate then rejected six `-ise` forms in the new prose, because the
      shared dictionary's en-GB-oxendict policy prefers `-ize`; all six were
      rewritten at equal length so no line needed rewrapping. `make fmt`,
      `make markdownlint` (0 issues, spelling clean, `typos.toml` current) and
      `make check-fmt` (113 files unchanged) pass on the committed document.
      The code files are byte-identical to the certified tree, so the code
      gates carry over by content identity: the support-module diff still
      hashes to `516df4f259af7920`.

- [x] (2026-11-21) Round-20 attribute-expansion repair of the publication
      gate. The eleventh whole-plan assessment
      (`EP-11-2-1-whole-plan-52875e63-20261121T0325Z`, head `52875e63`)
      reported that an attribute path can name a procedural macro whose
      expansion replaces the item the parse shows, and that the Round-19
      certificate recorded the boundary target only as a phase inside
      `make test`.
      - The hole is real and was proved on throwaway sources with
        `rustc --edition 2024 -Zunpretty=expanded`: a module annotated
        `#[attr_macro::inject]` expands to the macro's items, and
        `#[cfg_attr(all(), attr_macro::inject)]` expands identically, so a
        seventeen-variant decoy can parse while the build exports eighteen.
        `#[derive(attr_macro::EvilDerive)]` appends a whole `enum Derived` to
        the item's scope, which is the same route through the compiler's own
        `derive` path.
      - The repair rests on a measured property rather than on a naming
        convention. `use attr_macro::inline; #[inline] fn f() {}` is rejected
        by rustc with `E0659: inline is ambiguous`, so a single-segment
        attribute path in a compiling crate is always the compiler's own; and
        `clap_builder` 4.6.7's real attribute surface has no multi-segment
        path at all. `support/clap_publication/expansion.rs` therefore refuses
        every multi-segment path, trusts a single identifier only when it is
        on a closed list of the compiler's attributes, reads `derive`
        arguments against the nine built-in derives, and recurses into
        `cfg_attr` through the same audit. It runs first in
        `analyze_error_kind`, so every parsed file is audited, not only the
        declaring one.
      - Controls: the trees `module_tree/attribute_macro`,
        `module_tree/cfg_attr_attribute_macro` and `module_tree/derive_macro`
        are refused with their own reasons, `classes.rs` adds
        `imported_attribute_macro` and `unknown_derive`, and
        `module_tree/builtin_attributes` is an accepted tree carrying a derive
        list, `non_exhaustive`, `allow`, `doc`, and a `cfg_attr` that applies
        `allow`, so the repair cannot degrade into refusing ordinary
        annotations. Every fixture was probed with
        `rustup run nightly-2026-10-16 rustc`: the accepted tree compiles
        clean, and each refusal tree's only diagnostic is `E0433` for the
        deliberately absent `inventory_macros` crate, which is the same shape
        the Round-17 and Round-18 fixtures already rely on.
      - Non-vacuity, each mutation restored byte-identically under a SHA-256
        check: disabling the attribute allow-list fails the classes case and
        the two attribute-macro trees; disabling the derive allow-list fails
        the classes case and `derive_macro`; removing the `cfg_attr`
        recursion fails `cfg_attr_attribute_macro` alone; and unwiring the
        audit call fails all five. The four mutations fail disjoint sets of
        tests, so each guard owns its own evidence.

- [x] (2026-11-21) Round-20 certificate on the frozen tree, which became
      commit `63106ab8`. `make fmt`, `make check-fmt` (113 files unchanged),
      `make typecheck`, `make lint` (rustdoc, Clippy and Whitaker clean;
      docstring coverage 1044/1044, 100.0%), `make markdownlint` (0 issues in
      113 files, spelling gate clean and `typos.toml` current), `make nixie`
      (114 diagrams), `make test-workflow-contracts` (729 passed, 1 skipped),
      `make test` and the standalone `make boundary` all pass, run
      sequentially and each started once. `make test` ran 122 binaries with
      3226 passed, 0 failed and 44 ignored, and the Python suite 128 passed
      with 5 skipped. The standalone `make boundary` — the acceptance item the
      Round-19 certificate left open — passed with 44 passed, 0 failed and 10
      ignored in 31.70 s, so the assessment's request is answered on this
      candidate without a load-blocked or allowance-killed run. The focused
      `clap_error_coverage` suite passes 83 tests, up from 77. Typecheck and
      lint reported in seconds because their Rust blobs are byte-identical to
      the preceding run's, where Clippy and Whitaker ran in full; the
      intervening change is documentation and spelling configuration only.

- [x] (2026-11-21) Two certificate attempts were refused before the green one,
      and both refusals were repaired in the source rather than silenced.
      `make lint` failed on fifteen denied `clippy::shadow_reuse` errors in
      `item_attributes`, whose arms bound `item` inside a function whose
      parameter was also `item`; the parameter is now `declaration` and the
      lint stays denied. The next attempt passed nine gates and failed only
      `make markdownlint`, whose spelling sub-gate read the identifier
      `analyze_error_kind` in this plan as a misspelling; a backtick-bound
      pattern was added to `typos.local.toml` and the generated `typos.toml`
      was regenerated and committed, which is the route the spelling policy
      prescribes for a real identifier.

- [x] (2026-11-21) Round-21 derive-binding repair of the publication gate. The
      twelfth whole-plan assessment
      (`EP-11-2-1-whole-plan-8055cee0-20261121T0637Z`, head `8055cee0`)
      reported that `expansion.rs` accepted a derive when its name appeared in
      `INERT_DERIVES`, so the check tested the spelling rather than the
      binding: `use inventory_macros::Inject as Debug;` followed by
      `#[derive(Debug)]` invokes the imported procedural macro, which appends
      its output to the annotated item's scope. It also asked this plan's
      header to carry one permitted bare `Status:` value.
      - The hole was proved with `rustc --edition 2024 -Zunpretty=expanded` on
        throwaway crates whose proc-macro crate emits
        `pub enum ErrorKind { A, B, C }` from a derive declared as `Inject`.
        Renaming that derive to `Debug` in the `use` item appends the enum
        beside the annotated `Marker`, and importing a derive literally named
        `Debug` does the same. A local `mod std` re-exporting the derive as
        `Debug` makes `use std::fmt::Debug;` reach it, and
        `extern crate injector as std;` reaches it through the root.
      - Three routes do not shadow, which is what keeps the rule narrow. A
        `use std::fmt::Debug;` trait import leaves the built-in derive in place
        and expands to `impl ::core::fmt::Debug for Marker`; an external glob
        bringing in a derive literally named `Debug` is rejected as
        `E0659: Debug is ambiguous`, so a compiling crate is not redirected by
        one; and a local `macro_rules! Debug` beside `#[derive(Debug)]` still
        produces the built-in impl, because bang macros are a separate macro
        kind.
      - `expansion.rs` now computes each module's `shadowed_derives` from that
        module's own explicit `use` bindings and refuses a built-in derive
        whose name one of them rebinds. A binding whose first path segment is
        `std`, `core` or `alloc` is trusted, because the standard library
        exports no procedural derive, unless the module rebinds the root itself
        through `mod std`, `extern crate … as std`, or any other local binding
        of the name. `imports.rs` records each explicit binding together with
        its root so that question is answerable, and inline modules are audited
        against their own bindings because Rust modules do not inherit `use`
        items.
      - Controls: the trees `module_tree/imported_derive` and
        `module_tree/poisoned_root` are refused with the derive-binding reason;
        `classes.rs` adds `rebound_derive` and `rebound_root`; and
        `module_tree/builtin_attributes` now carries the reviewed
        `use std::fmt::Debug;` behind a where-clause, so the accepted direction
        is exercised rather than assumed.
      - Non-vacuity, each mutation restored byte-identically under a SHA-256
        check of `expansion.rs` at `7946deb2`: emptying the shadowed set fails
        the four new cases; dropping the root-rebinding clause fails
        `poisoned_root` and `rebound_root` alone while the accepted tree still
        passes; and refusing every compiler root fails the accepted tree and
        the real `clap_builder` inventory count. The focused
        `clap_error_coverage` suite is 87 tests, up from 83.
      - The header now reads `Status: IN PROGRESS`, the one permitted value
        that describes an implementation delivered into an open review, with
        the narrative moved below it.

- [x] (2026-11-21) Round-21 certificate on the frozen tree, which became
      commit `a6a7d0d9`. `make check-fmt` (113 files unchanged),
      `make typecheck`, `make lint` (rustdoc, Clippy and Whitaker clean;
      docstring coverage 1044/1044, 100.0%), `make markdownlint` (0 issues in
      113 files, spelling gate clean and `typos.toml` current), `make nixie`
      (114 diagrams), `make test-workflow-contracts` (729 passed, 1 skipped),
      `make test` and the standalone `make boundary` all pass, run sequentially
      and each started once. `make test` ran 122 binaries with 3230 passed, 0
      failed and 44 ignored, and the Python suite 128 passed with 5 skipped.
      The standalone `make boundary` passed with 44 passed, 0 failed and 10
      ignored in 39.25 s. The focused `clap_error_coverage` suite passes 87
      tests, up from 83. The scrutineer bound the run to one candidate before
      and after: HEAD `8055cee0`, eleven changed paths, changed-set hash
      `78498069`.

- [x] (2026-11-21) The first Round-21 certificate attempt was refused at
      `lint-clippy` with three denied `clippy::uninlined_format_args` errors in
      the new `bail!` calls of `expansion.rs`, so Whitaker and docstring
      coverage never ran on that tree. The three format strings now capture
      `origin` directly, the lint stays denied, and the re-taken certificate
      covers all three lint stages.

- [x] (2026-11-21) Round-22 replay onto `origin/main` `1c6faeb7`, the landing
      of PR #589 ("Enumerate missing required configuration values with supply
      routes", 7.3.1). The branch was 61 commits ahead and one behind, with no
      merge commits in the range, so the replay used the linear form: `git -c
      core.attributesFile=/dev/null -c merge.conflictStyle=zdiff3 rebase
      --merge --no-fork-point --no-update-refs --no-autostash
      --reapply-cherry-picks --keep-empty --empty=stop --onto 1c6faeb7
      0dbd7bd7`. Weave was bypassed deliberately: no tracked `.gitattributes`
      rule selects it here, and the only selection came from the host's
      ambient global attributes file, which is not repository consent. Old head
      `0b755383` is preserved at `refs/recovery/<branch>-old-head-20261121`
      and the target at `refs/recovery/<branch>-target-20261121`. New head is
      `4fab1719`; `git range-diff 0dbd7bd7..0b755383 1c6faeb7..4fab1719`
      matches all 61 commits, twelve of them carrying only the resolutions
      below, with no added, missing or empty commit.

- [x] (2026-11-23) Round-23 replay onto `origin/main` `6ec295f4`. Main
      advanced by seven commits while the Round-22 gates ran — the latest
      documentation style guide, root-type validation for the bridge source,
      the `cargo-orthohelp` IR-cache bounds, a `trybuild` bump, the phrase
      checker at v0.1.4, the `bumpy_road_function` policy note and the
      superseded-run cancellation — and GitHub reported the PR conflicting.
      The same linear procedure replayed the now 62 commits with one conflict:
      both sides had added an `## Unreleased` section, so the resolution keeps a
      single `## Unreleased` and orders this branch's `### Added (clap error
      translations)` and `### Changed (clap error behaviour)` before main's
      `### Fixed (root type validation)`. The Round-22 head `74a38f94` is
      preserved at
      `refs/recovery/11-2-1-replay-1c6faeb7-head-20261123`. The final head is
      `31ba5716`, and `git range-diff` over the two ranges `1c6faeb7` to `74a38f94`
      and `6ec295f4` to `31ba5716` matches every commit except the one carrying
      that resolution.

- [x] (2026-11-24) Round-24 repair of a derive-binding bypass the twelfth
      whole-plan assessment found. `Imports` stored one root per explicitly
      bound name, so a later import overwrote an earlier one. A type and a
      derive macro occupy different namespaces, so
      `use inventory_macros::Inject as Debug;` beside
      `use std::fmt::Debug as Debug;` compiles, and `#[derive(Debug)]` still
      invokes the procedural macro: keeping only the `std` root would trust the
      decoy. Every binding is now kept, and a built-in derive name is trusted
      only when all of its roots are compiler roots. Two decoy fixtures cover
      both source orders, `derive_masked_by_std` and `std_masked_by_derive`.
      A `rustc` probe reproduced the exploit before the repair — the module
      compiled with both imports and called the derive's appended method — and
      the non-vacuity check restored last-root semantics in a throwaway copy,
      which failed `derive_masked_by_std` alone. The focused gate passes 89
      tests, up from 87.

- [x] (2026-11-24) Round-25 refusal of every non-enum binding of the
      inventory name. The follow-up assessment found that the count is bound to
      a declaration, not to the path a consumer resolves, so a renamed
      re-export could export an eighteen-variant enum while the walk counted a
      file-level seventeen-variant decoy; the next round found the same shape
      as a type alias. The gate now refuses both at any depth, conditional or
      not, and closes the same class for a struct, union, trait or module
      declared under the name, because each leaves the export pointing
      somewhere the count never certified. The reviewed plain re-export
      `pub use kind::ErrorKind;` names the declaration itself and stays
      accepted, so the resolved `clap_builder` 4.6.7 source is unaffected.
- [x] (2026-11-24) Round-26 refusal of an unrenamed external re-export and of
      a conditional alias. `pub use inventory_provider::ErrorKind;` names
      another crate's inventory while a local decoy supplies the count, so an
      unrenamed path is accepted only when its root is one of this crate's own
      modules. The module-name set comes from the same crate-wide walk that
      already collects macro and import names. Five fixtures join the
      refused-tree table — `renamed_reexport`, `aliased_reexport`,
      `struct_reexport`, `external_reexport` and `conditional_alias` — and
      `reviewed_reexport` mirrors the resolved `clap_builder` shape, which must
      stay counted, so the refusals cannot become a blanket rejection. The
      rename walker is split so CodeScene's Complex Method advisory clears, and
      the item predicate is `const` for Clippy's `missing_const_for_fn`.

- [x] (2026-11-24) Round-27 resolution of the binding before the leaf. The next
      assessment found two shapes the leaf-only reading missed: a rename from
      `ErrorKind` to `ErrorKind` keeps an external path, and
      `pub use inventory_provider::*;` has no `ErrorKind` leaf at all yet can
      still supply the exported inventory. `classify_binding` now resolves the
      root before interpreting the leaf, so a same-name rename of a foreign
      item is `Foreign` and an external glob is refused outright. Two fixtures
      cover them — `same_name_rename` and `external_glob` — and
      `reviewed_reexport` still proves the local plain re-export is counted.
      CodeScene reports 10.0 for the module after one shared `any_leaf` walk
      replaced two near-identical traversals.

- [x] (2026-11-24) Round-28 scope and absoluteness repair, found by running
      the real gate rather than reasoning about it. The next assessment
      reported two more shapes: a leading `::` reaches the extern prelude, and
      a module name collected anywhere in the crate must not make an unrelated
      path local. Repairing the glob half exposed a regression the assessment
      had not named: refusing every external glob refused the real
      `clap_builder`, whose `builder/styling.rs` carries `pub use
      anstyle::*;`. Running `resolved_clap_builder_inventory_matches_the
      _reviewed_total` reproduced it as
      `builder/styling.rs binds the inventory name … fails closed`.
      - External globs are now a closed reviewed allow-list,
        `REVIEWED_EXTERNAL_GLOBS = ["anstyle"]`, in the same spirit as the
        closed attribute lists: a new upstream glob fails the gate until it is
        reviewed.
      - The leading `::` is carried from `ItemUse::leading_colon` and makes the
        path foreign regardless of local module names, so
        `module_tree/absolute_foreign_path` — an absolute path colliding with
        an unrelated `mod inventory_provider {}` — is refused.
      - A bare first segment is local only when the enclosing item list itself
        declares that module, so a same-named module elsewhere in the crate no
        longer counts. A `crate::`-rooted path stays local for the rest of its
        segments, because the reachability walk already certifies which files
        the compiler compiles; that is what keeps the real
        `use crate::error::ErrorKind;` in `builder/command.rs` accepted.
      - The `CrateScope` module set became dead and was removed rather than
        kept.
      - The full `clap_error_coverage` target passes 98 tests, 89 of them the
        publication subset, and the real-source test passes, which is the
        decisive evidence that the refusals did not become a blanket
        rejection.

- [x] (2026-11-24) Round-29 trace of `crate::`-rooted paths. The next
      assessment found that treating every segment after `crate` as local let
      `use inventory_provider as helper;` beside
      `pub use crate::helper::ErrorKind;` reach the dependency's inventory and
      still count the decoy. A `crate::` path is now local only while each
      segment names a module the crate declares, and a `use` alias in the same
      scope does not count as a module declaration. The crate-wide declared
      module set is restored for that purpose only; the enclosing-scope set
      still decides a bare first segment. The new `module_tree/crate_alias_path`
      decoy is refused, the real `use crate::error::ErrorKind;` stays accepted,
      and the full target passes 99 tests. CodeScene's argument-count advisory
      on the walker is cleared by grouping its state in a `PathWalk` struct.

- [x] (2026-11-24) Round-30 resolution in the actual scope, and of the glob's
      binding rather than its spelling. Two more shapes were reported, both of
      the same kind: a name was trusted where a binding had to be resolved.
      - `crate::X` resolves in the crate root's own scope, so the root-module
        set is now narrowed to the reported crate root file's top level. A
        `mod helper` nested inside another module no longer makes
        `crate::helper::ErrorKind` look local while Rust resolves it to a
        `std::io` alias.
      - A reviewed external glob root is accepted only when nothing in the
        crate binds that name. `use std::io as anstyle;` beside
        `pub use anstyle::*;` therefore no longer borrows the reviewed
        spelling for a different crate's exports.
      - Two decoys cover them, `nested_module_collision` and `aliased_glob`; the
        real `use crate::error::ErrorKind;` and the reviewed `anstyle` glob both
        stay accepted, and the full target passes 101 tests.

- [x] (2026-11-25) Round-31 closing the crate-path set instead of chasing
      shapes. Two more shapes were reported — a later `crate::` segment
      resolving to an alias inside an intermediate module, and an `extern
      crate` alias borrowing a reviewed glob root. Six rounds of adding one
      name check per shape had each been extended by the next, so the walk no
      longer approximates a resolver: a `crate::`-rooted binding of the
      inventory name is now a closed allow-list, `REVIEWED_CRATE_BINDINGS`,
      holding the single path the resolved source uses. Every other
      crate-rooted binding fails closed, which covers both reported shapes and
      any later variation of them without further patching. `extern crate …
      as` aliases now join the imported-name set the reviewed glob check
      consults.
      - A first attempt closed the external-glob set the same way and was
        reverted: it refused innocent fixtures and the real package for reasons
        unrelated to the inventory name, which the targeted `crate::` rule does
        not.
      - The real resolved source still counts 17, so the set is not a blanket
        refusal of the package it exists to check.
      - Two decoys cover the reported shapes, `nested_module_collision` and
        `aliased_glob`; the full target passes 103 tests, and CodeScene reports
        10.0 after the predicate was split rather than nested.

- [x] (2026-11-25) Round-32 binding the reviewed path's own segments. The next
      assessment found that the reviewed spelling was trusted before its
      segments were resolved: `pub use std::io as error;` makes
      `crate::error::ErrorKind` match the reviewed path while exporting
      `std::io::ErrorKind`. The reviewed path is now trusted only when the crate
      root declares its first segment as a module, so an alias voids it. The new
      `module_tree/aliased_module_segment` decoy is refused and the real
      `use crate::error::ErrorKind;` is still counted.
      - The `extern crate … as` collection had no control of its own: the
        `aliased_glob` fixture used `use`, and the table registered both new
        fixtures twice from an earlier insertion. The duplicate registrations
        are replaced by a distinct `extern_crate_aliased_glob` fixture using
        `extern crate std as anstyle;` beside `pub use anstyle::io::*;`, and the
        `use`-alias control is retained.
      - The 424-line `bindings.rs` was split into `bindings.rs` (154 lines) and
        a colocated `use_tree.rs` (296 lines); both are under the 400-line cap.
      - The full target passes 103 tests, Clippy is clean, and CodeScene
        reports 10.0 for both modules.

- [x] (2026-11-25) Round-33 voiding a reviewed glob root that names a local
      module. A `mod anstyle` inside the error module, re-exporting `std::io`
      under another name, reached a different inventory while the reviewed
      spelling still matched; no `use` or `extern crate` bound the name, so the
      imported-name check alone trusted it. A reviewed glob root is now also
      voided when any item list in the crate declares a module of that name.
      The `module_tree/local_module_glob` decoy is refused and the real
      `pub use anstyle::*;` still counts. The full target passes 104 tests and
      Clippy is clean.

- [x] (2026-11-25) Round-34 normalizing a module's name where it is collected.
      The collectors stored `module.ident.to_string()`, which keeps an `r#`
      prefix, while path comparisons normalized through `identifier_name`. A
      `mod r#anstyle` therefore evaded both the local-module check and the
      reviewed-glob check. Both collectors now normalize with the same helper
      the comparisons use, so one rule lives in one place. The
      `module_tree/raw_local_module_glob` decoy is refused, the plain
      local-module control still fails, and the real `pub use anstyle::*;`
      still counts. The full target passes 105 tests and Clippy is clean.

- [x] (2026-11-25) Round-35 refusing a multi-segment internal glob. A
      `pub use self::local::alias::*;` descends into `local`, where `alias` is a
      `use` alias for another crate, while this walk checks segments against the
      enclosing item list. The reviewed source uses only one-segment internal
      globs (`use super::*;`, twenty-one times), so a glob whose path is local
      and more than one segment now fails closed; one segment reaches only the
      enclosing module, which the walk has already audited. The
      `module_tree/nested_local_glob` decoy is refused and the real
      `use super::*;` forms still count. The full target passes 106 tests and
      Clippy is clean.

- [x] (2026-11-25) Round-36 applying the depth rule to explicit leaves. The
      same nested-alias shape reached an explicit `ErrorKind` leaf, which the
      depth rule had covered only for globs. A local path of more than one
      segment now fails closed whether its leaf is a glob, a name or a rename,
      and one segment still reaches only the enclosing module. The reviewed
      source has no local multi-segment path to the name, so it still counts 17.
      The `module_tree/nested_local_path` decoy is refused and the full target
      passes 106 tests, with the real-source test passing on its own once the
      host's `cargo metadata` contention cleared.

- [x] (2026-11-25) Round-37 requiring every leaf of a reviewed group to be
      reviewed. `written_paths` reports only the leaves it can render, so
      `pub use crate::{error::ErrorKind, helper::*};` passed the allow-list on
      its reviewed leaf while the glob supplied another crate's inventory. A
      group is now reviewed only when its total leaf count equals the number of
      rendered paths and every one is reviewed, so a glob or rename beside a
      reviewed path fails closed. The
      `module_tree/grouped_foreign_glob` decoy is refused and the reviewed
      `crate::error::ErrorKind` control still counts. The full target passes 108
      tests and CodeScene reports 10.0.

- [x] (2026-11-25) Round-38 verifying the reviewed glob's own crate. The gate
      trusted a glob rooted at `anstyle` on its spelling without checking the
      crate it names. Rather than assert that `anstyle` exports no inventory,
      the gate now resolves each reviewed glob crate from the same graph and
      refuses it if any of its names is `ErrorKind`, at any depth:
      `reviewed_glob_supplies_no_inventory` walks the resolved crate's sources
      and `verified_reviewed_globs` wires it into the main test. The resolved
      `anstyle` 1.0.14 declares no `ErrorKind`, so the real source still counts
      17, and the property is now established rather than assumed. CodeScene
      reports 10.0 for the three touched modules.

- [x] (2026-11-25) Round-39 completing the export audit. Two findings: the
      audit read only file-level items and treated every glob leaf as safe, so a
      nested `pub enum ErrorKind` re-exported through a glob was invisible; and
      `normal_dependency` matched `package.name` rather than the edge's
      `NodeDep.name`, which is the import binding Cargo records, so a renamed
      dependency would be missed. The walk now descends inline modules and reads
      `macro_rules!` transcriptions, treats a glob as unproven unless it
      re-exports a sibling module the file declares (the reviewed `anstyle`
      shape) or reaches `crate`/`self`/`super`, and matches the edge by its
      binding name. The audit moved to a colocated `glob_exports.rs` (160 lines)
      so `source.rs` stays under the cap and each file has one concern. The real
      `anstyle` 1.0.14 passes the stricter walk, the full target passes 108
      tests, and CodeScene reports 10.0 for all three modules.

- [x] (2026-11-25) Round-40 judging a dependency glob by its whole root, and a
      local macro by its transcription. Two more shapes: the glob rule inspected
      only one path segment, so `pub use std::io::*;` slipped through, and the
      macro rule only saw a literal `include!` or `ErrorKind`, so a wrapper
      macro re-emitting `include!("hidden.inc")` slipped through. A glob is now
      judged by the root it writes and is unproven unless that root is a sibling
      module the file declares or `crate`/`self`/`super`; an item macro is
      unproven unless a local `macro_rules!` of that name transcribes nothing
      unreadable. A `macro_rules!` definition itself declares nothing, so it is
      skipped. The real `anstyle` 1.0.14 passes both stricter rules, the full
      target passes 108 tests, Clippy is clean and CodeScene reports 10.0.

- [x] (2026-11-25) Round-41 resolving crate-rooted dependency globs and
      auditing redirected module files. Two more shapes: a `crate::`-rooted glob
      could traverse an alias (`pub use std as alias;` beside
      `pub use crate::alias::io::*;`), and a `#[path]` redirect could load a
      file outside the scanned tree. A `crate::`-rooted glob of more than one
      segment is now unproven, and any `#[path]` redirect in the audited crate
      is reported rather than followed. The glob rule also only applies to trees
      that actually contain a glob — the first cut treated a `crate::`-rooted
      name import as a glob and refused the real `anstyle` `use
      crate::reset::RESET;`. The real `anstyle` 1.0.14 passes, the full target
      passes 108 tests, Clippy is clean and CodeScene reports 10.0.

- [x] (2026-11-25) Round-42 resolving `self`/`super` glob paths, conditional
      redirects, and attribute expansions in the dependency audit. Three more
      shapes: `self::alias::*` can traverse a `use` alias exactly as a
      multi-segment `crate::` path can; `#[cfg_attr(all(), path = "…")]` applies
      a redirect the immediate-attribute check missed; and the audit read parsed
      items without the attribute audit, so a procedural attribute or derive
      could add an `ErrorKind` the parse never shows. Multi-segment
      `self`/`super`/`crate` globs are now unproven, the redirect check is the
      shared recursive `declares_module_path`, and the audit runs
      `refuse_unverified_attributes` over every file before trusting its items.
      The Window leg's `Test and Measure Coverage` step and the Linux `Publish
      dry run` step failed on the previous head for reasons unrelated to this
      diff: the publish step is the known main-owned release-ordering blocker
      recorded as issue #414.

- [x] (2026-11-25) Round-43 pinning the glob crate by identity. Two more
      static-audit gaps were reported — a leading `::` on a dependency glob and
      a symlinked dependency module — and each round of the static audit had
      found one more shape it could not prove. No static audit of an arbitrary
      crate can establish a negative about every shape it might contain, so the
      trust is now made reviewable instead of unbounded: the glob's crate is
      pinned by name, version, source and checksum in `REVIEWED_ANSTYLE`,
      exactly as `clap` and `clap_builder` are. Any change to that crate's
      contents fails the gate for review. The static audit stays as
      defence in depth, and the resolved `anstyle` 1.0.14 satisfies both. The
      full target passes 108 tests and Clippy is clean.

- [x] (2026-11-25) Round-44 enforcing the checksum pin. The pin was recorded
      but never compared: `verify_metadata_identity` checks name, version and
      source only, and `verified_lock` compared lock checksums for `clap` and
      `clap_builder` alone, so `REVIEWED_ANSTYLE.checksum` was unused. The glob
      crate's lock entry is now selected from the dependency edge and checked
      with `verify_lock_identity`, and a negative control
      (`changed_glob_checksum_is_refused`) changes only the checksum and
      requires the identity check to refuse it. The full target passes 109
      tests, Clippy is clean and CodeScene reports 10.0.

- [x] (2026-11-25) Round-45 making the checksum control gate-level, pinning the
      renamed-edge behaviour, and correcting the documents. Three findings, all
      fair: the checksum control called `verify_lock_identity` directly, so
      removing the stage's glob check would not have failed any test; the
      renamed-edge matching had no metadata control; and the design and ADR
      said every accepted path needs a local-module root while the gate also
      accepts the reviewed external glob. The lock stage is now
      `verify_lock_stage(document, resolved)` — the function the gate calls,
      taking the resolved versions rather than `Package` values so a synthetic
      lock can drive it — and `changed_glob_checksum_is_refused_by_the_lock_stage`
      runs it against a committed fixture lock, refused when only the glob
      checksum changes. `renamed_edge_is_matched_by_its_binding` deserializes
      two `NodeDep` edges (the type is non-exhaustive) and shows the binding
      matches while a same-package different-binding edge does not. Both
      documents now state the reviewed external-glob exception, its identity
      boundary and that the static walk is defence in depth rather than a proof.
      The full target passes 110 tests, Clippy is clean and CodeScene reports
      10.0.

- [x] (2026-11-25) Round-46 driving the renamed-edge control through the gate's
      resolution. The predicate test would have passed had `normal_dependency`
      reverted to matching `package.name`, so the control now builds a
      synthetic `Metadata` graph — kept as `metadata/renamed_edge.json`, since
      the struct is non-exhaustive — in which the binding `anstyle` names a
      package called `other` while an unreferenced package really is named
      `anstyle`. `renamed_edge_resolves_through_its_binding` drives
      `resolved_dependency`, requires `other` to be selected, and requires the
      identity check to refuse it. A behavioural mutation adding
      `&& package.name == name` to the matcher failed the control with "the
      resolved graph has no normal anstyle dependency"; the file was restored
      byte-identically under SHA-256. The full target passes 110 tests and
      Clippy is clean.

- [x] (2026-11-25) Round-47 second dependency edge. The fixture had one edge,
      so the package named `anstyle` was present but never examined, and a
      matcher accepting either the edge binding or the package name would still
      have passed. A second normal edge now binds the `anstyle` package under
      `renamed_anstyle`, so such a matcher finds two candidates and fails while
      the correct one selects `other`. The focused control passes.

- [x] (2026-11-25) Round-48 replay onto `origin/main` `c2d63075` and the
      header's current state. Main advanced nine commits, including PR #593,
      which published **ADR-0026 (profile field redaction)** — the number this
      branch's gate ADR had taken in the previous replay. The 90-commit series
      was replayed with the documented Weave bypass. Conflicts: the contents
      index (main's ADR-0026 entry beside ours), the v0.11.0 migration guide
      (main's new section 15 and its "Four areas" count), and two Outcome
      paragraphs. The gate ADR is now **ADR-0027**, and the header names the
      current base and ADR while keeping the earlier replay as history. The
      full target passes 110 tests on the replayed head, Clippy is clean, and
      the PR reports `MERGEABLE` again.

- [x] (2026-12-03) Round-68 pre-merge review repairs. The review on
      `d4a6db1dd` left fourteen open threads. The module-glob finding was
      valid defence in depth: `Imports::may_bind` consulted the crate-wide name
      set for bare `crate::*` globs but not for a glob naming a declared
      module, so `use crate::helpers::*;` could import a macro under
      `compile_error`. The clause now also accepts a declared-module glob, a
      unit control fails without it, and the new `module_glob_inert_macro`
      fixture records that the export guard refuses the same shape first.
      The missing-subcommand classification finding is out of 11.2.1 scope by
      recorded sequencing: main's roadmap 11.2.5 owns the reclassification of
      `DisplayHelpOnMissingArgumentOrSubcommand`, and this branch records the
      display-only behaviour in the changelog and migration notes. The
      documentation findings were valid and are corrected: the 2026-11-19
      replay's ADR is 0024 (not 0033), the boundary record names the
      Round-66/67 certificate, the outcomes no longer describe the task as
      unchecked or M2 as pending, and the roadmap distinguishes the
      compile-time length assertion from the publication gate. Focused suite:
      175 passed.

- [x] (2026-12-03) Round-67 cfg-gated macro-definition refusal. The refreshed
      pre-merge check named a selection with no control: `local_transcription`
      walked `macro_rules!` definitions in source order, so a
      `#[cfg(any())]`-gated later definition with a benign body masked the
      enabled definition that emits `ErrorKind`, and the audit accepted a call
      the compiler expands to the inventory. The lookup now fails closed when
      any matching definition carries `cfg` or `cfg_attr`; the new `rstest`
      case failed with `found [false]` before the fix, and an integrated
      `audit_glob_sources` control pins the refusal. A second pair of controls
      covers the `cfg_attr(all(), cfg(any()))` route, and removing only the
      `cfg_attr` half of the guard turns both red. The refreshed pre-merge
      Developer Documentation row then asked for a complete module inventory;
      the developers' guide's "Ownership and pieces" list now names all 27
      `clap_publication` modules with one-line purposes. The focused
      `clap_error_coverage` suite passes 173 tests.

- [x] (2026-12-03) Round-66 certificate on `97a1a513c`. The host's
      compile-admission queue drained enough for the full sequential local
      certificate: `make check-fmt`, `make typecheck`, `make lint`,
      `make test` (4188 tests passed, 0 failed, across 146 result lines;
      `prepare::prepare_boundary_fixtures` passed inside `boundary-prepare`,
      the boundary suite reported 72 passed, 0 failed and 11 ignored, and
      pytest reported 115 passed and 22 skipped), `make markdownlint`,
      `make nixie`, `make test-workflow-contracts` (785 passed, 2 skipped)
      and the focused `clap_error_coverage` suite (169 passed). Hosted
      pull-request run `47041579223` and dispatch run `47041606700` are green
      on every job on this head; the dispatch `Publish dry run` passes on
      both legs against the published 0.12.0 pair. The whole-plan assessment
      found no in-scope implementation defect and asked for this certificate,
      the corrected publication records and the issue-link reconciliation;
      all three are now addressed. Roadmap 11.2.1 is checked.

- [x] (2026-12-03) Round-66 replay onto `origin/main` `4513bf4e` and the
      yanked-dependency repair. Main landed #796 (pinning and verifying the
      Markdown formatter); the 134-commit series replayed with no conflicts.
      Hosted CI then exposed an environment change rather than a branch defect:
      every published `pin-project-lite` release up to 0.2.18 was yanked, and
      the boundary fixture's fresh offline resolution could no longer select
      the workspace's pinned 0.2.16, so `boundary-prepare` failed with
      "version 0.2.16 is yanked". Upstream's v0.2.19 release notes and issue
      #100 confirm a soundness fix (`project_replace` accepted beside
      `PinnedDrop`), and `cargo update -p pin-project-lite --precise 0.2.19`
      moves the workspace lock to the only non-yanked release, whose warmup
      download also restores the fixture's offline resolution. The plan base
      and the replay records were refreshed.

- [x] (2026-12-02) Round-65 assessment repairs on head `d9199a3ee`. The
      whole-plan assessment found the macro classifier still checked a
      transcription's emitted attributes with an always-false binding
      predicate, so a call-site `use inventory_macros::Inject as Debug;` beside
      a wrapper emitting `#[derive(Debug)]` escaped as a built-in derive; it
      also found a displaced Rustdoc fragment on `path_redirect`. The call-site
      bindings now thread through both the argument and transcription checks,
      the wrapper verdicts are one `rstest` table including the call-site
      rebound derive, and three integrated `audit_glob_sources` controls pin
      the refusal of that shape, the nested-argument invocation and the
      emitted binding. The focused `clap_error_coverage` suite passes (169
      passed), as do `make check-fmt` and `make lint` including Whitaker and
      docstring coverage; both changed files score 10.00. Committed as
      `4956da5dc` and force-pushed with the lease bound to `d9199a3ee`.

- [x] (2026-12-02) Round-64 replay onto `origin/main` `7c9f34ab`. Main landed
      #782 (the Phase 11 localization reference model), which publishes its own
      **ADR-0032** and rewrites design §6.1.1 and the roadmap's 11.2
      introduction as a reference-model contract. The 129-commit series was
      replayed with the Weave bypass; conflicts were the contents index, the
      design section, the roadmap introduction and several record commits. This
      branch's implementation notes stay in §6.1.1 where the implemented gate
      is described, and the gate ADR moved to **ADR-0033**, past main's
      ADR-0032, through its file name, H1 and every reference.
- [x] (2026-12-02) Round-63 replay onto `origin/main` `380fd222`. Main landed
      #795 (workflow-contract file split) and #725 (serde-visible keys in
      generated CLI and collection merges). The 127-commit series replayed with
      no conflicts, and `git range-diff` matches it exactly. This round also
      completes the release attribution: the clap entries and guide sections
      live in the unreleased records, the deep grouped-import refusal control
      was added, and the PR description's numbering ends at ADR-0033.
- [x] (2026-12-02) Round-62 assessment repairs on the release replay. The
      assessment found that a deeper grouped import, `use
      evil::inner::anstyle::{self};`, was recorded under the second segment
      rather than the immediate parent, so the reviewed-glob guard could miss
      the binding; `Segments` now tracks the parent explicitly and a unit
      control covers the three-segment shape. Because published v0.12.0 does
      not export `CLAP_ERROR_IDS`, the clap entries moved out of the dated
      `[0.12.0]` CHANGELOG section into `## Unreleased`, and the migration
      guidance moved to a new `docs/unreleased-migration-notes.md` linked from
      the contents index and the users' guide; the v0.12.0 guide no longer
      claims the behaviour. The contents index's ADR-0031 description is whole
      again after the ADR-0033 row was placed after it. The PR description
      names ADR-0033 and records the published 0.12.0 crates. Gates:
      check-fmt, typecheck, lint, markdownlint, nixie, focused target (154
      tests) and standalone boundary (72 passed, 0 failed, 11 ignored).
- [x] (2026-12-01) Round-61 publication verification re-check. Main's
      release-prepared tree coincides with the published v0.12.0: crates.io
      reports `ortho_config` and `ortho_config_macros` at 0.12.0, so the
      packaged library now verifies against a macro crate that carries the
      derive that caused the E0432 dry-run failure. The roadmap's #761 wording
      is updated: the mismatch no longer applies, and the box waits on the
      sequential local certificate and on both dispatch `Publish dry run` jobs
      for the final candidate. A dispatch run on the replayed head is the check.
- [x] (2026-12-01) Round-60 replay onto `origin/main` `00d273c3`. Main landed
      five commits, including the v0.12.0 release preparation (#778), which
      rewrote the migration guide into a task table, moved the Unreleased notes
      into a dated `[0.12.0]` section, and published its own ADR-0030 (CLI
      layer presence) and ADR-0031 (release-helper Cargo configuration trust).
      The 126-commit series was replayed with the Weave bypass. Conflicts were
      the contents index, the CHANGELOG, the v0.11.0 and v0.12.0 guides, the
      users' guide and several record commits. The final tree was rebuilt from
      main plus this branch's content: the two clap CHANGELOG sections, the
      missing-input and inventory sections of the migration guide (as
      unnumbered headings with table rows in main's new task table), and the
      gate's index row. The gate ADR is now **ADR-0033**, past main's ADR-0030
      and ADR-0031. Main's release also restores the `Bump confinement tests`
      CI step this branch had accidentally reverted in an earlier replay, and
      the workflow now carries it again.
- [x] (2026-12-01) Round-59 formal-review repairs. The fresh review on
      `8a15ad461` raised eleven findings. Repaired in the test-support gate: a
      `{self}` import now binds its parent module so the reviewed-glob guard
      sees it; a `crate`/`self`/`super` glob whose first segment is a crate-root
      `extern crate` alias refuses every unresolved name; `test` and `derive`
      attribute paths are refused when the module binds the name explicitly;
      and the local-transcription lookup compares the definition's identifier
      rather than the rendering, so a benign local wrapper is provably clean.
      Each has a unit control, and disabling its fix makes that control fail.
      Documentation corrections: the developers' guide no longer assumes
      `lib.rs`, two gate references name ADR-0033, and the boundary summary
      names the Round-53 result. Maintainability: the three lock-identity tests
      are one `rstest` table, the transcription-attribute tests are two
      `rstest` tables with nested `cfg_attr` cases added, the inert lists and
      the macro-transcription audit each moved to their own module, and
      `add_tree` was flattened to satisfy the branching lints. The
      `transcription_path_override` fixture now places its inventory where the
      emitted `#[path]` resolves it. Gates on this tree: check-fmt, typecheck,
      lint, markdownlint, nixie, standalone boundary (72 passed, 0 failed, 11
      ignored) and the focused target (153 tests).
- [x] (2026-12-01) Round-58 replay onto `origin/main` `99144015`. Main landed
      #790 (CLI spelling opt-outs in the derive), which adds two CHANGELOG
      sections and migration-guide section 6 with its impact-table row. The
      122-commit series was replayed with the Weave bypass. Conflicts: the
      CHANGELOG's Unreleased section and the guide's impact table and section
      block; this branch's missing-input and inventory sections moved to 7 and
      8, the intro's cross-reference followed, and the "Common errors and
      fixes" appendix stays last. The gate ADR remains **ADR-0033**.
- [x] (2026-12-01) Round-57 replay onto `origin/main` `1391620c`. Main landed
      #777 (bounded recursive configuration inheritance), which adds the
      `MAX_EXTENDS_DEPTH` limit, the `ExtendsDepthExceeded` error and a new
      migration-guide section 5 plus an impact-table row. The 120-commit series
      was replayed with the Weave bypass. Conflicts: the CHANGELOG's Unreleased
      section, the guide's impact table and section block (this branch's
      missing-input and inventory sections moved to 6 and 7, and the guide's
      "Common errors and fixes" appendix stays last), and one trailing blank
      line at EOF. No gate renumbering was needed: main's ADR-0028 and
      ADR-0029 remain, and the gate ADR stays **ADR-0033**.
- [x] (2026-12-01) Round-56 replay onto `origin/main` `e529b610`. Main advanced
      two commits: #789 (a per-field scalar parser hook for `CsvEnv`) and #791
      (Windows drive-less rooted and drive-relative injected paths, which
      publishes main's own **ADR-0029** and a new migration-guide section 4).
      The 118-commit series was replayed with the Weave bypass. Conflicts: the
      contents index, the migration guide's impact table, section numbering and
      intro (main's Windows section 4 ahead of this branch's missing-input and
      inventory sections, now 5 and 6), the CHANGELOG's Unreleased section, and
      the previous round's label repair. Because main now owns ADR-0029, the
      gate ADR moved to **ADR-0033** through the file name, its H1, every
      inbound reference, the manifest comment and the gate's module docs; main's
      ADR-0029 links are untouched. The glob audit's function documentation,
      split by the previous round's helper insertion, is restored.
- [x] (2026-12-01) Round-55 assessment repairs on the Round-54 replay. The
      whole-plan assessment found that the replay's CHANGELOG conflict
      resolution had truncated the file after the conflict, deleting 556 lines
      of main's Unreleased fixes and release history; the file was rebuilt from
      `de5da700` with only this branch's two clap sections added. Three stale
      ADR labels (design §6.1.1, the developers' guide and this plan) were
      corrected to ADR-0033. The reviewed-glob audit gained a boundary control
      that drives the whole audit: a crate-root `extern crate … as alloc;` with
      a child's `use alloc::Inject as Debug;` is refused as a rebound derive,
      a genuine `std` import stays accepted, and disabling the crate-root scope
      makes the refusal case fail. The roadmap record now separates local
      results (timed suites load-blocked) from the hosted certificate.
- [x] (2026-12-01) Round-54 replay onto `origin/main` `de5da700`. Main advanced
      five commits: #727 (roff request injection), #780 (deep-merged sibling
      nested environment keys, which publishes its own **ADR-0028**), #688
      (boundary deadline evidence), and two dependency bumps. The 113-commit
      series was replayed with the Weave bypass. Conflicts: the contents index,
      the v0.12.0 migration guide's intro, section 3, and impact table (main's
      environment-merge section merged ahead of this branch's missing-input and
      inventory sections, renumbered to 4 and 5), and the CHANGELOG's Unreleased
      section. A committed diff3 marker region in `docs/contents.md` was
      resolved rather than replayed. Because main now owns ADR-0028, the gate
      ADR moved on to ADR-0033 through the file name, its H1, every inbound
      reference, the Cargo manifest comment and the gate's module docs. The
      glob audit's crate-root lookup was also corrected: it compared Cargo's
      absolute crate-root path with source-relative parse keys, leaving the
      scope empty, and now strips the source root, fails closed on a missing
      root, and has unit tests for both.
- [x] (2026-11-30) Round-53 review repairs on the Round-52 replay. The formal
      review on `e20c14fa` returned seven further findings across three rounds
      of whole-plan assessment: qualified macro calls lost their path, a
      combining-mark identifier was dropped, transcription attributes and
      transcription-emitted `use`/`extern` bindings were unaudited, the path
      scan joined a keyword to the following identifier, and CodeScene failed
      `tokens.rs` for string-heavy arguments. All are repaired with a
      decoy-backed refusal fixture per shape and a unit test per rule; the
      keyword-collision fixture was proved non-vacuous by reinstating the
      flagged scan in a throwaway copy and watching it fail. `tokens.rs` now
      takes a `Rendered` newtype and scores 10.00. The final certificate on
      `a796108c` is `make check-fmt`, `make typecheck`, `make lint`,
      `make markdownlint`, `make nixie`, `make test` (140 binaries, 128 Python
      tests) and standalone `make boundary` (72 passed, 0 failed, 11 ignored),
      with the focused target at 133 tests.
- [x] (2026-11-30) Round-52 replay onto `origin/main` `6b435941`. Main landed
      #779 (exclude hidden subcommands from localized diagnostics), which
      touches the same localizer code this branch rewrites, and the PR became
      conflicted. The 103-commit series was replayed with the Weave bypass.
      Two commits conflicted: the matrix commit, where `docs/design.md` kept
      main's hidden-subcommand precedence rules alongside this branch's
      display-only wording and `steps/mod.rs` kept both new step modules; and
      "Keep the detail clap supplies", where `clap_error.rs` kept main's
      `visible_subcommand_names` beside this branch's parser-reason and
      conflict-kind helpers. `git range-diff` differs only at those two
      commits and no commit is missing. Two repair commits follow: one removes
      a duplicated closing brace the second resolution left (the shared line
      after the conflict markers), and one moves main's two end-to-end
      hidden-subcommand tests and their helpers into `tests_hidden.rs`
      because the merged `localizer/tests.rs` exceeded Whitaker's 400-line
      module cap. Gates on the replayed tree: `make check-fmt`,
      `make typecheck`, `make lint`, `make markdownlint` and `make test`
      (135 binaries and 128 Python tests, no failures) all pass. The branch
      is force-pushed as `278ac399`.
- [x] (2026-11-29) Round-51 replay onto `origin/main` `0fa57cc2`. Main advanced
      four commits that deliver the nested-build warmup work: #771 warms the
      workspace test targets before `make test` runs them, #772 prepares the
      boundary fixtures outside the timed contracts, #774 warms the
      cargo-orthohelp bridge target, and #775 waits on readiness rather than a
      fixed delay in the bridge-build probes. This supplies the warmup that
      issue #759 asked for. The 99-commit series was replayed with the Weave
      bypass; the single conflict was `.config/nextest.toml`, where our
      clap-error override block was kept and main's rewritten
      boundary-paragraph comment adopted in place of our stale copy. Gates on
      the replayed head: `make check-fmt` (119 files unchanged),
      `make typecheck`, `make lint` (rustdoc, Clippy, Whitaker and 100%
      docstring coverage) and `make test` all pass. The first `make test`
      attempt failed in the new `test-warmup` stage: the golden agent-context
      tests' 480-second child-build deadline expired while every compile slot
      on the host was held by other agents (a 205-request queue), and the
      interrupted build left the bridge marker that made the redaction case
      refuse. Once admission cleared, the cold bridge build took 13m17s of
      wall time against 15s of user CPU. After confirming the marker's owner
      pid was dead, the marker was cleared, the bridge target warmed once
      outside the timed harness, and the full run passed: 135 test binaries
      with no failures and 128 Python tests passing (5 skipped). Standalone
      `make boundary` then passed on the same tree: 72 passed, 0 failed, 11
      ignored, after its preparation step. Hosted run `46230521687` is green
      on every job of the pull-request lane for `208656f2`: both `build-test`
      legs (Linux 23m24s, Windows 43m54s), both Clippy legs, `msrv`, and all
      three packaging dry runs, with CodeScene and Gecko also passing.
- [x] (2026-11-28) Round-50 replay onto `origin/main` `de2e7ae1`. Main advanced
      six commits, including PR #748 (Fluent isolation marks) which created its
      own `docs/v0-12-0-migration-guide.md`, and PR #754 which published
      **ADR-0027 (agent-context summary locale selection)**. The 98-commit
      series was replayed with the Weave bypass. Conflicts: the contents index
      (main's ADR entries beside ours), both migration guides, the users' guide
      and two ExecPlan paragraphs. The two v0.12.0 guides were merged into one:
      main's dependency-version and isolation-marks sections first, then the
      clap missing-input-help and inventory sections renumbered, with the intro
      and impact table widened to cover both changes. The gate ADR is now
      **ADR-0033**, re-targeted through the file, its H1, every inbound
      reference and that commit's message. The full target passes 110 tests on
      the replayed head and the PR reports `MERGEABLE`.
- [x] (2026-11-26) Round-49 hosted certificate and the two remaining blockers.
      On head `2ef02429`, hosted run 45714124311 passes `msrv`, both Clippy
      legs, all three packaging dry runs, and on both `build-test` legs every
      step except `Publish dry run`. On Linux `Lint`, `Workflow contract tests`
      and both `Test and Measure Coverage` runs pass, and the Linux coverage log
      records the boundary suite at 44 passed and 10 ignored. On Windows the
      general `Lint` step is skipped, and the Clippy-only lint plus both coverage
      runs pass. Locally, `make check-fmt`
      (118 files unchanged), `make markdownlint`, `make lint` and the full
      `clap_error_coverage` target (110 tests) pass. Two blockers remain, both
      outside this branch's authority:
      - **`Publish dry run`.** The step packages `ortho_config` and verifies the
        packaged sources, which resolve `ortho_config_macros` from the registry
        at the declared `0.11.0` requirement. The workspace has not been
        version-bumped since the 0.11.0 release (`239f53cd`, 2026-11-15), and
        main's #589 added `#[proc_macro_derive(RequiredConfigSchema, …)]`
        afterwards, so the verification compiles against a published macro
        crate that cannot contain it: `error[E0432]: unresolved import
        ortho_config_macros::RequiredConfigSchema`. This branch changes nothing
        under `ortho_config_macros/`, and the two pre-replay dispatches that
        passed the step (43796595772 on `6d421d5f`, 43815862535 on `18c53fdd`)
        did so because those trees still matched the published crates. The
        check is therefore red for every branch until the next release bumps
        the version and publishes both crates in lockstep; making it a
        per-pull-request signal again is recorded as issue #761.
      - **Standalone `make test` and `make boundary` locally.** `make test`
        fails only at `cargo-orthohelp --test compile_time`'s own 900 s child
        deadline, a file this branch does not touch; `make boundary` fails only
        on its 440/900 s nested-build allowances. Every failure observed is a
        deadline or allowance exhaustion under compile-admission saturation
        (queues of 100-640 for two days), never an assertion or a compiler
        diagnostic. The hosted runs cannot stand in for these two targets:
        CI invokes a coverage action rather than `make test` or
        `make boundary`. Four boundary attempts recorded 25/19, 28/16, 30/14
        and 28/16 passed/failed; in the last, every failure is an allowance
        exhaustion while a nested Cargo invocation waited for a sibling, plus
        one probe-start timeout, and no assertion and no compiler diagnostic
        appears in any of them.

- [ ] (2026-11-26) **Impasse on the two external blockers.** The implementation
      is complete and the whole-plan assessment agrees that no in-scope
      implementation defect remains on `d1336ba8`. What stops equilibrium is
      outside this branch's authority:
      1. **Publication.** `Publish dry run` fails with `E0432` for
         `RequiredConfigSchema`, because the packaged 0.11.0 crate is verified
         against the published 0.11.0 macro crate and the tree has carried an
         unpublished additive macro since #589. Owner: the release process — a
         version bump publishes both crates in lockstep — and, separately,
         issue #761 for making the check meaningful between releases.
      2. **A quieter host — resolved.** Standalone `make test` and
         `make boundary` needed nested Cargo builds to finish inside main's
         own deadlines while compile admission held all four slots with queues
         of 100-640. Main then landed the structural remedy this branch had
         filed as #759 and #760: #771 warms the workspace test targets before
         `make test`, #772 prepares the boundary fixtures, #774 warms the
         bridge target and #775 removes a fixed delay. On the Round-51 replay
         both targets passed under continued saturation — `make test` at 135
         binaries and 128 Python tests with no failures, `make boundary` at 72
         passed and 0 failed — after the bridge target was warmed once outside
         the timed harness. The warmup's own golden-test stage can still lose
         its 480 s child deadline to a 205-deep queue, as the first attempt
         did; the remedy is to run it again, not to widen the deadline.
      This item stays unchecked while publication verification (#761) remains
      outside this branch's authority; the logs under `/tmp` and hosted run
      `46236589852` are the evidence.

- [x] (2026-11-21) Round-22 conflict dispositions. Five paths conflicted, and
      every one was resolved by preserving both sides' intent rather than by
      choosing a side wholesale:
      - `docs/contents.md` conflicted three times as both sides appended
        entries; main's ADR-0024 and ADR-0025 entries stay, and this branch's
        gate ADR is indexed as ADR-0026.
      - `ortho_config/tests/documentation_examples/simple_runs.rs` took a
        union of the two `SimpleRun` entries in id order, because both sides
        inserted into the same slot.
      - `docs/v0-11-0-migration-guide.md` conflicted three times. Main's
        released text and its new nested-requirement section are kept; this
        branch's clap sections were already moved to the v0.12.0 guide by the
        re-version commit, so they are not restored here.
      - `CHANGELOG.md` keeps this branch's `## Unreleased` clap entries above
        main's `## [0.11.0] - 2026-11-15` section and drops the duplicate clap
        sections that the re-version commit had moved.
      - The ExecPlan's Outcomes paragraph took the newer Round-21 wording.

- [x] (2026-11-21) The gate ADR moved from 0022 to **ADR-0026** during the
      replay of `02c37347`, because main published ADR-0022 (coverage target
      root), ADR-0023 (explicit structured-output declarations), ADR-0024
      (enumerated missing required values) and ADR-0025 (selected-subcommand
      enumeration) while this branch held 0022. The file was renamed with
      `git mv`, its H1 and every inbound reference were swept in the same
      commit — the design, the developers' guide, both migration guides, the
      `docs/contents.md` index, the `CHANGELOG`, the `ortho_config` manifest
      comment, the gate and fixture module docs, and the ExecPlan — and that
      commit's message was rewritten to name 0026. Main's own ADR-0024 and
      ADR-0025 references were left untouched. Two bare "ADR-0024
      negative-control paragraph" references in this plan's round records were
      missed by the first sweep and corrected in the final replayed commit.

- [x] (2026-11-23) Round-22 certificate on the frozen tree, HEAD `4fab1719`,
      working tree clean, branch reflog showing no commit after the rebase.
      `make check-fmt` (116 files unchanged), `make typecheck`, `make lint`
      (rustdoc, Clippy and Whitaker clean; docstring coverage 1044/1044,
      100.0%), `make markdownlint` (spelling gate clean and `typos.toml`
      current), `make nixie`, `make test-workflow-contracts` (729 passed,
      1 skipped) and the standalone `make boundary` (44 passed, 0 failed, 10
      ignored) all pass, run sequentially.

- [x] (2026-11-23) The test lane was certified in pieces because the host was
      saturated throughout: compile admission held all four slots with 140-640
      requests waiting, and a `cargo test` build of the test profile alone took
      35m39s. Two full-suite attempts therefore failed or were cut short
      without a diagnostic, and one harness kill left a documentation-cache
      `build.in-progress` marker whose recorded pid (3037493) was verified dead
      before the owner removed it. The failures were all deadline or cache
      artefacts, never an assertion or a compiler diagnostic:
      - `cargo-orthohelp --test compile_time::must_use_compile_tests` exceeded
        main's own 900 s child budget twice. This branch does not touch
        `cargo-orthohelp/tests/compile_time.rs` at all, and the isolated rerun
        spent its whole deadline with up to 292 requests queued ahead of its
        trybuild fixtures, so the failure is host load on a main-owned budget.
      - `clap_error_cli` hit its 600 s fixture-build budget. After warming the
        same `cargo build -p clap_error_matrix_fixture` without a deadline, the
        suite passed 9/9 in 0.63 s.
      - A `--no-fail-fast` run certified 28 targets green (including every
        `cargo-orthohelp` and `hello_world` target and the `ortho_config`
        library's 378 tests) and reproduced only the `compile_time` deadline.
      - The targets this branch changes were then run directly and all pass:
        `clap_error_coverage` 87 (up from 83), `clap_error_matrix` 24,
        `clap_error_translations` 25, `compile_fail` 2 harness cases covering
        all 65 `trybuild` and `ui` fixtures — including the two new
        `clap_error_matrix_length` and `clap_error_translation_non_exhaustive`
        cases — `localized_parse` 12, `rstest_bdd` 102,
        `documentation_examples_rust_tests` 65 and
        `documentation_examples_tests` 15. The Python suite passes 128 with
        5 skipped. Hosted CI, on unsaturated runners, remains the arbiter for
        the full `make test` form.

## Surprises & discoveries

The plan first incorporated merged PR #651 at
`ddba3578fae04227e426ea3a61aa2b24aa043232`. On 2026-11-09 it was restacked onto
the timeout-fix branch for PR #664 at
`501ab83134eaba0f9e97e1daeaa29c793a819c53`. The M0 probe observed `clap` and
`clap_builder` 4.6.7 in the workspace. The design's 4.6.0 identity is
illustrative, not the observed workspace resolution. M0 found that consumer
build scripts cannot bind to downstream resolution; the selected gate records
and checks only the explicitly supported workspace identity. The upstream API
inventory observed during M0 had 17 variants; the implementation must recount
the source resolved at gate time and compare it with a reviewed constant.

M0 (2026-11-09) falsified that binding. A dependency's build script cannot
observe its dependent's dependency resolution. The only consumption form where
the walk-up from `CARGO_MANIFEST_DIR` finds the governing lock is our own
workspace build; an external path consumer and an unpacked packaged consumer
both resolve to a lock that does not govern the build. The packaged case is
worse than a miss: Cargo 1.84 and later place a publish-time `Cargo.lock` next
to the packaged manifest, so the naive rule silently binds a file that
describes the publish-time resolution, including dev-dependencies the consumer
never compiles. Details and citations are in "M0 outcome".

The requested nine additions plus four existing entries total thirteen.
`InvalidSubcommand`, explicitly named by §6.1, is also required: ten new
translations produce fourteen translated entries and three sentinels.

The full workspace test run found one consumer of the superseded mapping.
`examples/hello_world` asserted that a missing-input parse error carried the
consumer's `clap-error-missing-subcommand` copy. Under the sentinel contract
that error is display-only, so the example now demonstrates a consumer override
on `clap-error-invalid-subcommand` (an unknown subcommand) instead. The
behaviour change is recorded in the users' guide and design §4.12.

The design's build-script outputs are removed by the selected mechanism. The
source inventory is read by a pre-publication test; because that runtime test
value cannot initialize a Rust const, keep a reviewed count constant in the
test source, compare the parsed source count to it, and use `const_assert_eq!`
only for matrix length versus the reviewed count.

PR #617 completed the reusable `ortho_l10n` extraction; PR #651 added pinned,
opt-in Kani/Verus tooling. The Fluent runtime and embedded catalogues now live
in `ortho_l10n`; the Clap adapter, exhaustive matrix, and Clap-specific
pre-publication test gate remain in `ortho_config`. The prover tooling's
integration fixtures validate the runner and its negative controls, not this
feature's production claims. This finite enum/catalogue mapping and bounded
source counter do not warrant a Verus proof; tests and explicit inventory
review are proportionate.

`DisplayHelpOnMissingArgumentOrSubcommand` currently maps to the missing
subcommand message. The new sentinel contract requires pass-through instead.
The current formatter reconstructs translated errors and preserves only a
rendered tail. Rich structured context preservation remains task 11.2.2.

A full local `make test` run can fail on the `ortho_l10n` boundary contract
without any defect in this change:
`consumer::workspace_facade_consumer_builds_and_tests` builds a cold
138-package consumer under the fixed 440 s `CARGO_DEADLINE` in
`ortho_l10n/tests/boundary/fixture_cargo/environment.rs`. On a saturated
compile-admission pool that budget expires while third-party crates are still
compiling, and the runner kills the tree. The discriminator is that the failure
reports a deadline with no rustc diagnostic.
`target/localization-boundary/cargo-target` is shared by every fixture, so
`make boundary` warms it and the next `make test` finishes the same test in
about 90 s. Treat a first-run deadline as environmental, warm the fixture
target, and re-run the gate instead of changing the deadline or the test.

M1 (2026-11-10) confirmed five implementation facts. clap's stock `NoEquals`
text is "equal sign is needed when assigning values to '--colour'", not the
"required" wording the catalogue uses, so the fallback control asserts "needed".
`DisplayHelpOnMissingArgumentOrSubcommand` exits with status 2 on stderr, while
`DisplayHelp` and `DisplayVersion` exit 0 on stdout; the CLI fixture pins all
three. Real clap parse errors carry every variable the new strings use; only
`Io`, `Format`, and a raw `InvalidUtf8` are context-free. The new BDD steps
needed a second module so both step files stay within the 400-line cap. The CLI
fixture is a workspace member because `tests/*/main.rs` auto-discovery does not
descend into `tests/fixtures/*/src/main.rs`, and the runner builds it once so
targeted runs work.

Negative controls were exercised and reverted. Mapping the three display-only
kinds back to a translated identifier failed all three display unit cases and
the missing-input BDD scenario, reporting that the catalogue was consulted
once. Deleting the `clap-error-no-equals` message failed the catalogue-presence
test, the real-parse `NoEquals` case, and the rendered snapshot. After both
edits were reverted, every affected suite returned green.

M2 (2026-11-14) settled where the duplicate-plus-omission control belongs. The
`rstest` case table *is* the enumeration of supported kinds, so a duplicated
case line silently drops the kind it replaced. The control therefore applies to
`CLAP_ERROR_IDS`, the inventory the suite consumes: replacing the
`DisplayVersion` row with a second `DisplayHelp` row keeps the length at 17 and
fails three independent checks. A duplicated case line remains undetectable by
construction; the production matrix, the reviewed constant, and the publication
gate are what bound the enumeration.

The gate uses `cargo metadata --locked --offline --filter-platform host-tuple`
with the workspace's default feature resolution and the host target platform.
`clap` and `clap_builder` are unconditional dependencies, so a wider graph
cannot hide the facade edge, and a `cfg`-conditional declaration in the
resolved source fails closed rather than narrowing the count.

`cargo fmt` here is rustfmt's own `cargo-fmt` 1.10.0, which rejects
`--workspace`; `make check-fmt` uses `--all`, so use `--all` in ad-hoc runs.

M3 (2026-11-15) could not use `mapsplice` for the roadmap completion. Both
`mapsplice replace docs/roadmap.md 11.2.1 <fragment>` and
`mapsplice replace docs/roadmap.md 11.2 <fragment>` fail closed with
`dependency anchor '11.2.1' was not found in the target roadmap`
(`error_class=dangling_dependency`), and an identity replacement of the
unchanged step 11.2 reproduces it. The validator resolves `Requires` references
against the roadmap with the addressed anchor removed and before the fragment
is spliced back, so any task another item depends on cannot be replaced. Task
11.2.3 is also required by a later step (line 819), which is why the step-level
replacement reported it. The roadmap item therefore received the minimal hand
edit the library would have produced: no numbering changes, three checkboxes
flipped, and two nested notes added, followed by the Markdown formatter and
gates. Recorded here rather than treating an infrastructure refusal as a pass.

Rebasing onto main on 2026-11-15 showed that an ADR number is a shared resource
across the whole estate, not a branch-local choice. ADR-0018 was free when M0.1
recorded this branch's gate decision, and main had taken 0018 and 0019 by the
time the branch returned. The replay had to renumber the ADR to 0020 inside the
commits that introduce it, not in a trailing fixup, or the history would carry
a commit that links to a file it does not create.

The local review's most severe finding was false: it reported that the six
publication `Cargo.lock` fixtures were untracked, while `git ls-files` lists
all six and `git check-ignore` matches none. Two further findings prescribed
`test_helpers::process`, a module that exists on main but not at the reviewed
commit, which is exactly why the rebase had to land before those findings could
be judged. The lesson is to check a review's premises against the commit it
names before either repairing or dismissing it.

The fixture locator was wrong in a way the passing gate could not show. The
suite derived the fixture path from the test executable's own directory, but
`cargo test` for this package places that executable under
`target/debug/build/ortho_config/<hash>/out/`, while the nested `cargo build`
writes the fixture to `target/debug/`. It passed only because the stale path
happened to resolve in earlier runs. Reading the executable back from Cargo's
JSON artefact stream removes the assumption entirely.

A `cfg` condition is the compiler's decision, not a fact the gate can read.
Skipping conditionally present items is fail-closed only when the skipped item
cannot matter; for a declaration the gate is trying to bind to an export, it is
fail-open, because a condition that holds makes the skipped item the real one.
The fifth assessment round found exactly that: the nested-declaration refusal
exempted conditional modules, and `#[cfg(all())]` — always true — hid an
eighteen-variant inventory behind it. The repair refuses every nested
declaration and leaves condition evaluation to the compiler that will perform
it.

Whitaker's rolling suite scores `?` as conditional logic, so a straight line of
fallible calls can be reported as a bumpy road. The coverage gate's single body
held fourteen `?` operators in four groups separated by blank lines and
verification calls, and the hosted run reported it as multiple clusters. The
rule is a property of the suite, not of this branch's logic; the repair is to
give each published stage its own function, which is also the shape the
developers' guide asks for. The installed suite lags the rolling release, so
`make lint` passing locally says nothing about this rule — only a hosted `Lint`
step can.

A rolling suite makes a hosted result time-stamped, not durable. Two runs on
the same commit can disagree: `43732128431` passed `Lint` and `43740038649`,
dispatched about forty minutes later on the identical head, failed it on seven
files the branch never touched. The second failure was not a regression and not
this branch's to repair: it named base-layer macro code that main refactored in
`1f4a5775` once the suite began flagging it. The lesson is to read an inherited
`Lint` failure against the current main tip before repairing it locally, and to
merge rather than duplicate an upstream fix.

The dispatched run also showed that `Publish dry run` fails for a reason this
branch cannot own. The step is dispatch-only, so no pull-request run exercises
it, and on Windows it fails with `E0432` while `cargo-orthohelp` verifies
against the registry's published `ortho_config` 0.10.0, which predates the
agent-context policy types. `cargo-orthohelp/Cargo.toml` and the failing
renderer are main-identical, so the code the branch carries is not what breaks
the step. The defect is release ordering: a crate can only verify against a
published dependency, so an `ortho_config` release carrying those types has to
exist before `cargo-orthohelp` can pass its own publish dry run. This change
cannot supply it, and main has not either as of `2117f1a3`.

A failure message that names a constant rather than the caller's value is a
diagnostic that points at the wrong bound. The lock helper printed
`FIXTURE_BUILD_DEADLINE` for every caller, so the 200 millisecond contention
case claimed a 600 second budget had elapsed and the 30 second build wait
claimed the same. The test that should have caught this asserted only the
prefix "stayed held past", which both messages share. Carrying the budget
alongside the deadline, and asserting the number inside the message, keeps the
report and the wait from drifting apart.

A deadline inside the design is not a tool timeout. `FIXTURE_BUILD_DEADLINE`
exists to turn a hung nested `cargo` into a diagnosable failure, so it is sized
for a compile on a runner doing one job, not for a shared admission queue
hundreds of requests deep. When a gate fails on that deadline, the
discriminator is whether any test body ran: here the outer build had already
taken eighteen minutes, the nested build was killed before it reached a
compiler slot, and the fixture directory held no binary. The repair is to wait
for the queue to shorten and rerun, not to widen a bound whose purpose is to
fail early.

A release is a fact that arrives without a merge conflict. `v0.11.0` was tagged
on main while the candidate's gates ran, and this branch held new sections under
`## Unreleased`. Git merged the changelog cleanly, because the only textual
change on the other side was the heading, and the result put the branch's
entries inside a released version. Nothing conflicted; the document was simply
false, and so was a migration guide describing sections the tag does not
contain. A branch that documents an unreleased change has to re-read the
release block it is writing into at merge time, and treat a new tag as a reason
to re-version even when `git merge` reports no conflict.

A parse is a lower bound on a crate's items, not on its inventory. `syn` reads
a macro invocation as one item and Rust substitutes the items it produces only
after parsing, so `pub mod error { include!("inventory.inc"); }` compiles an
inventory no file-level scan ever sees while a decoy beside it supplies the
count. The same holds for an imported macro whose body lives in another crate.
A fail-closed gate therefore has to treat "the parse saw no `ErrorKind` here"
as unproven rather than as a fact.

A refusal rule sound enough to close that gap can be strict enough to reject
the package it guards. Refusing every item-level macro invocation refused the
real `clap_builder` 4.6.7, which invokes a locally defined `test_find_words!`
at item level inside its own `#[cfg(test)] mod tests`. The rule that both
catches the decoy and admits the package is scoped to evidence: a
`macro_rules!` transcription in an enclosing item list is visible, so it can be
walked for the inventory's identifier and for the names it invokes, and every
other invocation stays refused. Reading the resolved crate confirmed the shape
the gate has to admit: no `include!` anywhere, one column-0 item macro,
`#[cfg(not(feature = "std"))] compile_error!(..)`, and the assertions macro
nested inside a function rather than at item level.

A macro's name is not its meaning. The gate kept a list of standard macros it
would trust without reading, and the list was consulted by name alone, so a
file that defined its own `assert_eq!` as an `include!` splice had that splice
read as an assertion. `macro_rules!` shadows a prelude macro of the same name,
and the same rule reaches an item-level `compile_error!`. Resolution order, not
list membership, carries the trust: the declaring file's own definitions must
be consulted first, and a name list can only speak for names the file does not
define.

Skipping a conditional subtree is not the same as being safe about it. Once a
`mod` carried a condition, the walk left the whole subtree unread, on the
argument that the condition might keep it out of the build. That argument only
covers the *count*: a condition can hold, so the file may perfectly well be
compiled, and a declaration inside it can name a file the walk then never
resolves. Inspecting the subtree while refusing to certify it closes that
without weakening the count, which is why the walk now tracks certified and
inspected files separately.

A deadline test on a millisecond budget is load-sensitive, and the load that
breaks it need not come from the diff.
`timeout_diagnostic_keeps_bounded_output_and_truncation_evidence` failed once
on the hosted Windows runner with `elapsed_ms=192` against
`effective_deadline_ms=150`, and the assertion's own evidence shows a race the
supervisor lost rather than a defect:
`stdout: bytes_seen=98363, bytes_captured=64, truncated=true` beside
`stderr: bytes_seen=23, bytes_captured=23, truncated=false`, so the probe's
stdout splice had been consumed while its stderr sentinel had already been
written but not yet drained. The test file came from #664 and this branch never
touched it — the whole repair range `8f946ca3..12432bfb` changes only
`clap_publication` support, its fixtures, and documentation — and the same head
passed both coverage steps on the same Windows image twenty minutes later in
the dispatch run. Attribution therefore rests on identity, not on the
coincidence that the failure landed in this PR's run: a rerun of the same head
is what separates a shared runner's scheduling from a candidate's behaviour,
and one red job is a datum until a second observation of the same input
contradicts it.

A comparison of two names is a comparison of two *normalizations*, and the gate
had one normalization in exactly one place. `tokens::macro_name` already
stripped `r#` from a rendered transcription token, because a nested
`r#include!` had been a reported hole; nothing else did. The asymmetry was
invisible from the code that had it, because each site looked locally correct:
a definition stored what it spelled, a call looked up what it spelled, and the
two agreed for every source that used one spelling. Only a source that spelled
the *same* identifier two ways in two places exposed it. The lesson is not
"remember raw identifiers" but that a rule about name identity has to be a
single function with one owner, and that a module which strips a prefix while
its neighbour compares rendered text is a defect waiting for a fixture. The
sweep that followed found the rule needed in six modules, not one.

A second observation is worth recording because it changed the shape of the
controls. Three of the ten fixtures are *accepted* trees, and two of those
(`raw_macro_invocation`, `raw_inline_hop`) fail before the repair rather than
after it. A repair that normalized every recorded name, but refused every raw
spelling outright, would pass all seven refusal controls while breaking honest
crates; without the accepted trees the suite could not tell the two apart. The
refusal cases prove the hole is closed, and the accepted cases prove it was
closed by resolving the spelling rather than by rejecting it.

A third: the empirical check that `r#macro_rules!` is rejected by rustc is what
kept the change smaller. Two `path.is_ident("macro_rules")` sites look like the
same defect and are not, because a raw spelling of that macro name does not
parse. Recording the probe's result in the Progress entry is what makes the
omission auditable rather than an oversight.

A parser reports syntax, so a gate built on one inherits a blind spot wherever
the compiler's meaning depends on something the syntax does not show. `syn`
reads `#[inventory_macros::inject] pub enum ErrorKind { .. }` as an enum with
an attribute, and so does a human; the compiler reads it as a request to
*replace that enum* with whatever the macro returns. Every shape the walk had
refused so far — a nested declaration, a `include!` splice, a relabelled import
— was recoverable from the parse once the gate knew what to look for. An
attribute macro is not: its output is not in the file at all, so no amount of
reading finds it. That is why the repair refuses the route instead of analysing
it, and why the argument that licenses the refusal is about the *compiler's*
name resolution (`E0659`) rather than about the macro's body.

The corresponding lesson is about where such a claim has to be proved. The
convenient version of "a built-in attribute name cannot be shadowed" is a
statement about Rust's name-resolution rules as documented; the useful version
is a two-line program that produces `E0659`, which is what the Progress entry
records. A rule that the whole exemption rests on deserves a probe that would
have failed if the rule did not hold.

The Round-20 argument that a built-in *attribute* name cannot be shadowed does
not carry over to derive names, and the difference is one resolution rule. An
attribute path resolves in the same macro namespace a `use` item binds, so a
same-named binding makes the attribute ambiguous; a `derive` argument does not,
because the prelude's derive is only a fallback and an explicit binding wins.
The probe pair that made the Round-20 exemption sound — `E0659` for the
attribute — produced a silent substitution for the derive on the same nightly.
"Names cannot be shadowed" therefore has to be established per position, not
per language.

The `macro_rules!` case is the counter-example that kept the rule small. Bang
macros and derive macros share the macro namespace in the reference, which
suggests a local `macro_rules! Debug` should interfere; the probe shows it does
not, and the built-in impl is still generated. Dropping the macro set from the
implementation removed a recursion, a question about textual scope between
sibling modules, and a refusal that no evidence supported. The design was
simplified by a measurement rather than by an argument, which is the cheaper
direction to be wrong in.

## Decision log

- 2026-10-14: propose the design's build-script mechanism, with M0 as an
  explicit feasibility decision. M0 later falsified its downstream identity
  assumption; see the outcome below.
- 2026-11-08: require identity and facade-edge evidence; the chosen mechanism
  narrows that guarantee to the supported workspace publication gate.
- 2026-11-09: M0 completed with a no-go for the original build-time binding.
  At the user's request, this revision selects the pre-publication workspace
  gate, preserving the public total-count requirement while removing
  unsupported consumer claims.
- 2026-11-09: amend design §6.1.1 and record the mechanism in an ADR before
  runtime implementation. Reconcile roadmap wording. The present change records
  the plan decision only.
- 2026-11-09: put metadata/source-count checks in a dedicated test-only
  publication gate. Keep the reviewed count constant in test source; compare
  the parsed count to it at test time, and assert matrix length against it at
  compile time. No build-script fixture or generated build output is needed.
- 2026-11-09: M0.1 complete. Design §6.1.1 is retitled "Pre-publication
  coverage gate" and states the workspace-only limit; §6.1 and §12 point at it;
  ADR-0033 records the decision and the rejected alternatives; roadmap 11.2.1
  and the developers' guide no longer claim a build script or a consumer
  guarantee; `docs/contents.md` indexes the ADR.
- 2026-10-14: include `InvalidSubcommand` and all three sentinels, following the
  complete-matrix requirement and the design rather than an incomplete list.
- 2026-10-14: use finite exhaustive tests for the matrix and property tests for
  source-count invariance. No Verus milestone is warranted for this bounded
  catalogue lookup and integration plumbing; reasoning and its limits follow.
- 2026-10-14: add no compatibility wrapper. Existing identifiers remain stable
  as required by the localization contract; the crate is pre-1.0.
- 2026-11-10: place the CLI fixture at repository-root
  `tests/fixtures/clap_error_matrix` beside the existing fixture members rather
  than inside `ortho_config/tests/fixtures/`, so it is not nested in a
  published package. The runner invokes `cargo build -p` once so a targeted
  suite run does not depend on `cargo test --workspace` having built it.
- 2026-11-15: run both nested Cargo invocations in this work — the fixture
  build and `cargo metadata` — through
  `test_helpers::process::run_with_deadline`, with explicit deadlines. The
  shared runner already owns process-tree cleanup and stream draining, and
  retains each stream's complete output, so the gate does not carry a second
  copy of that logic. Its deadline bounds time, not captured bytes.
- 2026-11-15: resolve the fixture executable from Cargo's JSON artefact stream
  rather than from the test executable's own directory. The nested build's
  profile and target directory are its own, so a derived path is an assumption
  the test cannot check.
- 2026-11-15: bind the inventory to the crate root Cargo reports for the
  package's unique library target, superseding the `manifest_path` wording in
  the requirements, the verification plan, and the milestone steps. A package
  may set `[lib] path` and keep an unused `src/lib.rs` beside the file it
  really compiles, so `src/lib.rs` is a default rather than a rule and the
  manifest's directory is not the file the compiler starts from. A package
  reporting no library target, or more than one, is refused.
- 2026-11-15: refuse an `ErrorKind` declared inside an inline module instead of
  counting it. The count is a file-level scan, so a nested declaration cannot
  be bound to the inventory the crate exports, and a compiled file-level decoy
  beside it would let the count describe the wrong enum. The declaration must
  also be the crate's only one; both conditions fail closed rather than
  choosing between declarations the gate can see.
- 2026-11-15: re-version this branch's notes to the release after v0.11.0.
  Main tagged v0.11.0 without these changes, so the clap entries stay under
  `## Unreleased` and the migration sections move to a new
  `docs/v0-12-0-migration-guide.md`. The published v0.11.0 guide is left as
  released apart from its own miscount, and ADR-0022 is left to main's
  coverage-root decision, renumbering this branch's gate to 0023.
- 2026-11-16: refuse an item-level macro invocation whose expansion the gate
  cannot read, rather than counting what the parse happens to show. The
  provable subset is narrow on purpose: a `macro_rules!` transcription defined
  in the same crate is walked for the inventory's identifier and for the macros
  it invokes, its call's arguments are scanned with it, and `compile_error!` is
  admitted because it declares no item. Everything else — every `include!` and
  every imported macro — fails closed. Admitting a locally defined macro is
  what keeps the resolved `clap_builder` certifiable, so the decision is
  evidence-scoped rather than a blanket ban.
- 2026-11-16: refuse a `mod` declaration whose default file names resolve to
  nothing the walk reads. The walk's regular-file filter exists so a symlink
  alias of the declaring module is not counted twice, and that same filter
  silently dropped a declared module file staged as a symlink, leaving the
  compiler to load source the gate never parsed. The empty candidate set now
  fails closed, and the alias control stays beside the new control so the two
  directions of the filter are pinned together.

- 2026-11-19: renumber the gate ADR a second time, to 0024. Main published
  ADR-0023 for explicit structured-output declarations while this branch held
  0023, and main's numbering is published, so this branch yields. The
  re-versioning decision of 2026-11-15 stands unchanged: the clap entries stay
  under `## Unreleased`, the v0.11.0 guide stays as released, and the clap
  migration sections live in `docs/v0-12-0-migration-guide.md`.
- 2026-11-19: refuse a nested macro invocation that does not resolve in the
  declaring file, unless it is one of the standard macros that expand only to
  an expression, statement, or literal. The earlier rule trusted an unresolved
  nested name because a macro "only receives tokens the transcription
  supplied", but a locally defined wrapper passes `include!("inventory.inc")`
  through without spelling the inventory's name, so the tokens argument does
  not hold. The inert list is closed for the same reason the item-level rule is
  narrow: a macro whose body the gate cannot read must not be assumed harmless.
- 2026-11-19: resolve a conditional module's file before skipping the hop. The
  gate cannot evaluate a condition and `#[cfg(all())]` always holds, so a
  conditional declaration can compile source the walk must read. A conditional
  `mod` whose default file names resolve to nothing is now refused; one that
  does resolve is still not certified, so the unconditional-reachability rule
  is unchanged.
- 2026-11-20: resolve a macro name against the declaring file's own
  `macro_rules!` scope before either inert list, at item level and for nested
  invocations. A list says what a standard macro of that name expands to, not
  what this file's definition of the name does, and Rust lets a local
  definition shadow a prelude macro. Consulting the list first accepted a local
  `assert_eq!` and a local `compile_error!` that spliced `include!`, while
  consulting the scope first still admits the standard names the resolved
  `clap_builder` uses.
- 2026-11-20: inspect a conditional module subtree instead of skipping it. A
  conditional hop cannot supply the count, because the gate cannot evaluate the
  condition, but its body and its declared files are still audited: a condition
  that holds compiles them, and a declaration inside one can name a file the
  walk would otherwise never resolve. The walk therefore carries a certified
  set and an inspected set, and a file reached both ways is re-walked under the
  stronger certification.
- 2026-11-20: resolve a `macro_rules!` name against the definitions textually
  in scope at the call, and audit the macro names a call's arguments invoke. A
  name is in scope only after its definition, so an item list is walked in
  source order; reading every definition in the list first let a later
  redefinition describe an earlier call. An item-position parameter pastes the
  arguments into the item list, so `paste! { include!("inventory.inc") }` is a
  second route that spells neither the inventory's name nor an unresolved
  transcription token.

- 2026-11-21: normalize raw identifiers through one function,
  `tokens::identifier_name`, at every site that records or compares a name,
  rather than stripping the prefix where the previous finding happened to
  point. The rule is a property of Rust's name identity, not of any one module,
  so duplicating it would let the next site drift. The glob root in
  `imports.rs` keeps its rendered form deliberately: only `crate`, `self` and
  `super` are classified there, Rust forbids a raw spelling of a path keyword,
  and an unreachable normalization would be untestable by construction.
  `is_error_kind_name` is exported from `audit.rs` so the nested-shape refusal
  and the file-level scan share one comparison instead of two that can differ.

- 2026-11-21: refuse any attribute path whose procedural expansion the walk
  cannot read, rather than trying to model what an attribute macro emits. A
  multi-segment path names a procedural macro or a tool attribute, so it is
  refused; a single identifier is trusted only when the compiler owns that
  name, which a compiling crate guarantees because a same-named macro makes the
  attribute ambiguous (`E0659`). The alternative — running the macro — is not
  available to a gate that must decide before publishing, and the alternative
  of trusting by name alone is exactly the hole that was found. The lists are
  deliberately closed and short: refusing a built-in the list omits costs one
  human review, while trusting a name the compiler does not own is the failure
  mode the gate exists to prevent.

- 2026-11-21: resolve a built-in derive name through its module's explicit `use`
  bindings before trusting it, rather than trusting the spelling. An explicit
  import shadows the prelude's derive, so `use … as Debug;` makes
  `#[derive(Debug)]` run an imported procedural macro that appends items the
  walk cannot read. A path rooted at `std`, `core` or `alloc` cannot name a
  procedural derive, so the reviewed `use std::fmt::Debug;` stays accepted,
  while a module that rebinds the root itself voids that exemption. Globs and
  `macro_rules!` definitions are not resolved, because a probe shows neither
  shadows: a same-named glob is `E0659`-ambiguous, and a bang macro of the name
  leaves the built-in derive in place.

## Outcomes & retrospective

The implementation is complete and delivery is not; Progress records the
current candidate and each repair. Acceptance criteria E1–E4 are implemented
and evidenced in Progress, and none is outstanding as an implementation
obligation. What this section does not claim is that the gate's refusal set is
closed: successive assessment rounds have each found a shape the preceding
round had certified, so the next round may find another. The users' guide
enumerates the matrix, names the override identifiers, and documents the
display-only and missing-input behaviour; the developers' guide owns the gate's
troubleshooting procedure and its variant-intake steps; the roadmap kept 11.2.1
unchecked until the final candidate carried a full certificate, which it now
has and records, with its finding and validation notes; and ADR-0033 records
the mechanism.

The gate is not claimed to have reached its final shape. Twelve whole-plan
assessment rounds have each removed a way for the count to describe a build the
compiler does not make: a conditional `mod` hop or file-level `#![cfg]`, a
condition applied through a nested `cfg_attr`, a `#[path]` redirect, an assumed
`src/lib.rs`, a declaration nested in an inline module — conditional or not,
because a `cfg` condition can hold and the gate cannot evaluate it — a nested
macro invocation, a conditional declaration whose module file the walk cannot
read, a local `macro_rules!` that shadows the standard macro an inert list
would trust, a conditional subtree skipped before its declared file was
resolved, an attribute path whose macro replaces the annotated item, and a
built-in derive name rebound by an explicit `use` import. A compiling or
counted shape the gate cannot prove now fails closed.

The hosted `Lint` blocker is cleared. The `bumpy-road-function` finding that
Whitaker's rolling suite introduced at `880939d1` fired only in files
byte-identical to `origin/main`, and main answered it in `1f4a5775`; the branch
took main's version by merging rather than duplicating the refactor, so no
branch-owned source carries the finding.

The hosted CodeScene check's one advisory finding, a duplication among the new
symlink controls, is repaired by extracting the staging they shared; the file
now reviews at 10.0 and the delta against `origin/main` reports no issues in
the checked changes. No CodeScene issue is outstanding.

The standalone `make boundary` acceptance item is closed on this branch. The
target has a green local run on each repaired tree, most recently 72 passed, 0
failed and 11 ignored in the Round-66/67 certificate, superseding the Round-53
result of 44 passed, 0 failed and 10 ignored in 31.70 s. Two attempts before
that were load-blocked under compile-admission saturation (35 passed, 9 failed,
10 ignored in 905.20 s, then 34 passed, 10 failed, 10 ignored in 907.83 s),
every one of those failures an allowance kill with no assertion or rustc
diagnostic.

The dispatch-only `Publish dry run` was red between releases until 0.12.0 was
published for both crates. The failure at the time was `E0432` for
`ortho_config_macros::RequiredConfigSchema`: the packaged `ortho_config` 0.11.0
was verified against the published 0.11.0 macro crate while the tree had
carried the unpublished derive since
[#589](https://github.com/leynos/ortho-config/pull/589). The dependency
mismatch and a verification-workflow change that could make the step meaningful
before a release are recorded in
[#761](https://github.com/leynos/ortho-config/issues/761); that issue remains
the structural follow-up for the next release window, and closing it does not
depend only on publishing new crates. It no longer describes this tree:
dispatch run `47041606700` on `97a1a513c` completed with `Publish dry run`
green on both legs, against the published 0.12.0 pair. The code head carrying
the 2026-11-20 repairs, `09a82c4e`, carries the full local gate certificate and
is green on every job of the pull-request lane, including CodeScene and Gecko.

An earlier instance of the same class is history: on `6d421d5f`, run
`43796595772` completed with step 38 green on Linux and step 37 on Windows,
because that head predates main's #661; `ef46b48d` then made `cargo-orthohelp`
import
`ortho_config::agent_context::{ExitClass, OutputContract, StdoutPurpose}`,
which the published `ortho_config` 0.11.0 does not have. Every
`cargo-orthohelp` file naming those types is byte-identical to `origin/main`,
so any head including #661 fails the step until a matching `ortho_config` is
published first. The pre-#661 red on `f891f86b` (run `43740038649`) was the
same class; the earlier "not reproducible" record is superseded rather than
deleted.

The local wall-clock reds recorded in earlier rounds are superseded. Every one
was a deadline or allowance kill with no assertion, output or exit-status
mismatch, and they occurred while the host's compile-admission pool was
saturated by unrelated work. On the frozen candidate `a0ba5f1b` all nine gates
pass in one sequential run, `make boundary` among them at 44 passed, 0 failed
and 10 ignored in 297 s, so the load attribution holds and no allowance,
deadline or admission setting was changed. The one in-repo source of that
contention is also gone: the build-lock regression test now contends on a lock
it stages itself, not on the lock every test process of the suite shares for
its 600-second build budget.

The plan incorporates the merged prover tooling from PR #651, and the nested
Cargo timeout fix that blocked validation on main has since landed from
[PR #664](https://github.com/leynos/ortho-config/pull/664) as squash
`eaf4c028`. Draft PR #588 is therefore based on `main` directly, with the
timeout fix inherited rather than carried. Formatting, lint, typecheck, and
full tests passed on the rebased candidate. Documentation and workflow-contract
checks also passed.

The earlier plan was approved on 2026-11-09, and M0 ran immediately. M0 ended
with a no-go for the original build-time identity binding: the evidence showed
that a dependency build script cannot reliably establish an external consumer's
governing Clap resolution. At the user's request, this revision selected the
pre-publication workspace gate. At that point the design and roadmap wording
needed reconciliation, the mechanism decision had no ADR, and no feature code
existed yet; all three were completed in M1–M3, and the paragraphs below keep
the validation record they were written from.

Earlier validation on main hit inherited 240-second packaging and 300-second
consumer deadlines. On the initial PR #664 parent (`26275a4e`), the ordinary
formatting, typecheck, lint, Markdown, diagram, and workflow-contract gates
passed. Packaging preparation with verification enabled and matching Makefile
flags allowed `make boundary` to pass 32 tests, with none failed and one
ignored. The subsequent full `make test` still failed two workspace consumers
at the 440-second deadline: 30 boundary tests passed and one was ignored.
Retained output showed dependency compilation and compiler-admission waits.
Neither an earlier exit-143 run nor that focused pass constitutes a full
test-gate pass.

The parent subsequently added whole-process-tree cleanup, bounded reader
collection, and an operating-system lease for the identifier fixture target.
Replay of the plan commit onto `501ab831` was conflict-free and unchanged under
`git range-diff`. Those implementation changes belong to PR #664. The current
candidate preserves them intact. Fresh `make fmt`, `make check-fmt`,
`make lint`, `make typecheck`, and `make test` passed. The full test run
included 35 passing boundary tests, none failed, and seven ignored; all three
workspace consumers passed. Python tests reported 119 passed and 16 skipped. No
deadlines, assertions, compiler-admission settings, or shared Cargo-cache
policy were changed by this plan revision. `make markdownlint`, `make nixie`,
and `git diff --check` passed; `make test-workflow-contracts` passed 394 tests
with two skipped. No validation exception is needed.

### Temporary PR base and return to main

Target draft PR #588 at `issue-644-nested-cargo-timeouts` until PR #664 merges.
The inherited parent head is `501ab83134eaba0f9e97e1daeaa29c793a819c53`;
preserve that replay boundary when publishing this stack. Only the plan commit
and its revisions belong to this branch above that boundary. Fetch the parent
and main again before implementation; any further restack requires validation
of the resulting candidate.

After PR #664 merges, the implementing agent can rebase this branch onto a
freshly fetched `origin/main` and retarget the PR to `main`. First verify the
parent's merge and landing, record the current remote head for an explicit
force-with-lease, and preserve recovery refs. Use the `rebase` skill to replay
only this branch's commits above the inherited parent boundary; do not replay
the timeout fix again if GitHub squash-merges it. Review any conflicts, retain
the parent fix, run the ordinary gates, then publish with the recorded lease.
If the parent is rewritten before merging, reconcile its old and new history
before choosing a replacement boundary. Returning to main does not grant
implementation approval.

This returned to main on 2026-11-15. PR #664 landed as squash `eaf4c028`, with
the follow-up review commit `9ede81a1` on top; `origin/main` stood at
`959dbd7e`. The eight branch commits were replayed onto that head with
`git rebase --onto origin/main 501ab831`, dropping the four timeout-fix commits
as already squashed. Two conflicts arose: this branch's ADR entry in
`docs/contents.md`, because main had taken ADR-0018 and ADR-0019, and the
ExecPlan status line. The ADR was renumbered to 0020 in every replayed commit
with a per-commit sweep, and the status line took the milestone's own wording.
The pre-rebase head is retained at `refs/recovery/11-2-1-prerebase`
(`ee3eed22`) for comparison. PR #588 already targets `main`, so no retarget was
needed beyond that.

M1 (2026-11-10) delivered the public matrix (`ortho_config::CLAP_ERROR_IDS` and
`ClapErrorTranslation`, exported through both the crate root and
`ortho_config::localizer`), the ten new en-US strings, and the runtime
consultation that skips the three display-only kinds. Focused suites pass: 22
matrix tests, 21 catalogue and real-parse tests, 17 localizer unit tests, 12
localized-parse tests, the whole BDD target with three new scenarios, and five
subprocess CLI cases covering help, version, missing-input help, a translated
parser error, and the unavailable-locale fallback. Full commit gates passed
before this milestone committed. M2 followed: the reviewed-count constant, the
pre-publication inventory gate, and its drift controls.

The delivery gates are complete on head `97a1a513c`. The full sequential local
certificate passed: `make check-fmt`, `make typecheck`, `make lint`,
`make test` (4188 tests passed, 0 failed, including the boundary suite at 72
passed and 115 Python tests), `make markdownlint`, `make nixie`,
`make test-workflow-contracts` (785 passed, 2 skipped) and the focused
`clap_error_coverage` suite (169 passed). Hosted pull-request run `47041579223`
and dispatch run `47041606700` are green on every job, and the dispatch
`Publish dry run` passes on both legs against the published 0.12.0 pair. The
2026-12-03 whole-plan assessment found no in-scope implementation defect and
named three follow-ups — the local certificate, corrected publication records,
and reconciliation of the issue links and #799's scope — all of which are now
addressed. Roadmap 11.2.1 is checked.

## Context and orientation

`ortho_config/src/localizer/clap_error.rs` owns `message_id`,
`localization_args`, and `localize_clap_error_with_command`. It currently
synthesizes identifiers from enum debug names, with exceptions for the four
shipped messages. `ortho_l10n/locales/en-US/messages.ftl` is the embedded
English catalogue, and `ortho_l10n` owns Fluent formatting, catalogue
embedding, and shared localization types. `ortho_config/src/localizer/mod.rs`
is the compatibility facade and owns the Clap adapter;
`ortho_config/src/lib.rs` exposes the crate-level API. The standalone
`ortho_l10n` runtime must not gain a Clap dependency.

`ortho_config/src/localizer/tests.rs` already tests Clap fallback, captured
context, and rendered tails; Fluent runtime tests live in
`ortho_l10n/src/tests.rs`. Extend coverage in separate focused modules rather
than growing a file beyond the repository limit. Behavioural tests use
`ortho_config/tests/features/localizer.feature`, steps in
`ortho_config/tests/rstest_bdd_support/behaviour/steps/localizer_steps.rs`, and
the `ortho_config/tests/rstest_bdd.rs` target. Check scenario registration when
adding cases. There is no current `ortho_config/build.rs`. Existing Cargo
metadata parsing helpers under
`ortho_l10n/tests/boundary/fixture_cargo/metadata.rs` belong to boundary-test
fixtures; inspect their scope before reusing or extracting them.

Fluent is the message format; a catalogue identifier names a message, and its
variables receive clap context. A sentinel is an enum value indicating that
clap itself owns display. Cargo metadata describes resolved package identities
and dependency edges; a package name alone is not an identity. `fluent-syntax`
is owned by `ortho_l10n`; keep syntax and formatting assertions there unless a
specific `ortho_config` integration test justifies an explicit dev dependency.

## Conformance basis

This plan is based on the roadmap and design files at the baseline commit
above. No separate Terms of Reference governs this task. Roadmap 11.1.1 is
checked complete and its promoted command-localization API exists. Recheck that
prerequisite and the live source after approval or any rebase.

Trace the three requirements as follows:

- R1, design §6.1 and roadmap 11.2.1 strings: M1, fourteen catalogue-rendering
  cases and CLI tests; M3, consumer documentation.
- R2, design §6.2 exhaustive public matrix: M1, independent inventory,
  uniqueness, public-import, override, and pass-through tests.
- R3, design §6.1.1 total-count mechanism, as amended by
  [ADR-0033](../adrs/adr-0033-pre-publication-clap-coverage-gate.md): M0
  evidence and selected deviation; M0.1, design/ADR/roadmap reconciliation; M2,
  workspace identity gate, source count comparison, matrix const assertion, and
  deliberate drift controls.

Read these references before implementation; they own the surrounding rules:

- [Core design](../design.md) and
  [CLI localization design](../cli-localization-design.md): localizer
  ownership, fallback semantics, matrix, and the authoritative gate.
- [cargo-orthohelp design](../cargo-orthohelp-design.md),
  [clap-dispatch integration][dispatch],
  [agent-native CLI design](../agent-native-cli-design.md), and
  [improved errors](../improved-error-message-design.md): adjacent consumers
  and contracts; this task does not redesign their schemas or dispatch.
- [rstest fixtures](../rust-testing-with-rstest-fixtures.md),
  [doctest guidance](../rust-doctest-dry-guide.md),
  [dependency injection][injection], and
  [rstest-bdd guide](../rstest-bdd-users-guide.md): fixture ownership,
  executable API examples, injected inputs, and scenario registration. The
  requested `rtest-bdd-users-guide.md` spelling has no file; this is its actual
  repository path.
- [Fluent libraries](../localizable-rust-libraries-with-fluent.md),
  [complexity guidance][complexity], for fallback and small modules; the
  [scripting standards](../scripting-standards.md) govern repository scripts.
- [ADR 0015](../adrs/adr-0015-localization-runtime-boundary.md) and the
  [users' guide](../users-guide.md) describe the extracted runtime boundary;
  keep Clap-specific APIs in `ortho_config`.
- [ADR 0033](../adrs/adr-0033-pre-publication-clap-coverage-gate.md) owns the
  pre-publication coverage gate and supersedes the build-time identity
  mechanism design §6.1.1 previously proposed.
- [ADR 0017](../adrs/adr-0017-consumer-side-prover-tooling.md), the
  [Kani/Verus tooling plan](import-prover-tools.md), and the
  [developers' guide](../developers-guide.md#kani-and-verus-verification-tools)
  describe optional proof tooling. Ordinary gates do not install or run provers.
  `FORMAL-EMPTY` is a non-success result, and tooling fixtures are not feature
  proofs. If later evidence warrants production verification, register
  production sources, their proof/refinement relationship, inputs and bounds,
  assumptions, expected check, and a negative control; run the exact registered
  proof gate. Do not use the import plan's fixtures as proof of this feature.
- [Documentation style](../documentation-style-guide.md),
  [contents](../contents.md), and [layout](../repository-layout.md): document
  placement and test target registration.

Use the `execplans`, `codegraph-mcp`, and `rust-router` skills for planning and
Rust design; follow the router to `rust-unit-testing`, `rust-verification`, and
`proptest` for the relevant verification work. Use `firecrawl-mcp` for
unresolved external contracts, `logisphere-experts` for design review,
`commit-message` for commits, and `pr-creation` for publication. Reuse existing
metadata helpers only if their boundary-test ownership permits it; do not
introduce a dependency from the standalone localization runtime to Clap. Before
any helper extraction, search for an equivalent and document ownership and
permitted reuse in the developers' guide. Publication-gate helpers belong only
to test support and the gate.

## Verification plan

### Model, preconditions, and representation

Let I be the explicitly supported `clap_builder` identity, recorded by package
version, registry/source identity, and Cargo.lock checksum. Let E(I) be the set
of top-level `ErrorKind` variants parsed from the `manifest_path` resolved for
that identity by workspace `cargo metadata --locked --offline`. The gate also
checks that the selected production `clap` package and its normal dependency
edge resolve to I for the configured publication target and features. Unknown,
overridden, ambiguous, mismatched, or incompletely audited cfg-dependent
inventories have no accepted E(I) and fail the gate.

Let N(I) be the reviewed integer constant in the matrix test for I, and M the
public sequence of matrix pairs. Each pair has a real `ErrorKind` and either
`Translated(id)` or `DisplayOnly`; D is the three display variants from §6.1.
The publication test requires the freshly parsed source count to equal N(I).
Rust's `const_assert_eq!` separately requires `len(M) == N(I)`. The source
parser's runtime result cannot initialize a Rust const. Therefore a source
variant addition fails the publication test until reviewed; after updating
N(I), a missing or extra matrix row fails the compile-time assertion. The
assertion alone is not an upstream-source-growth detector.

The remaining postconditions are that each member of E(I) occurs exactly once
in M; exactly D receives the sentinel; every other row names a unique,
renderable embedded English message; runtime lookup agrees with M; and
display-only errors return unchanged without consulting the localizer. The
finite coverage argument is that distinct keys drawn from E(I), together with
`len(M) == N(I) == |E(I)|`, cover the inventory. Length equality alone lacks
the distinctness premise. This is a review argument discharged for the concrete
inventory, not a machine-checked theorem. No contractual business algorithm or
unbounded semantic kernel is introduced, so Verus, Kani, and solver scaffolding
would not improve the relevant assurance. Never use `assume`, `admit`, or
trusted bodies to bypass a proof.

Axioms are Cargo's locked workspace resolution and metadata contracts, the
selected registry package's source layout, clap's published type and context
contracts, Rust's typed enum constructors and const evaluation, and Fluent's
parser/formatter contract. Tests exercise our use of these boundaries; they do
not purport to prove those dependencies correct. The gate establishes only the
repository's configured publication graph, not downstream consumer graphs.

### V1: exact inventory and uniqueness

Add `ortho_config/tests/clap_error_matrix.rs` with an independently enumerated
`rstest` table for the exact supported `clap_builder` identity. Check pairwise
key uniqueness, identifier uniqueness, exact expected kind membership, and the
sentinel partition. Compare the table length with the reviewed identity count
using the compile-time assertion; the publication gate independently counts
source variants. Compile imports through both `ortho_config` and
`ortho_config::localizer`. Use the standard `assert_eq!` macros, following the
developers' guide's scoping of `googletest` and `pretty_assertions` to the
profile test modules rather than to new tests elsewhere.

The witnesses include every supported real kind and all three sentinels.
Replace a row with a duplicate while keeping length unchanged: the
uniqueness/inventory test must fail. Remove or add a row: the M2 const
assertion must fail. These controls prevent a shared production/test omission
from looking exhaustive.

### V2: messages, overrides, and missing context

Keep catalogue syntax and Fluent rendering assertions with `ortho_l10n`, which
owns `fluent-syntax` and the embedded resources. In
`ortho_config/tests/clap_error_translations.rs`, verify that every translated
matrix identifier has an actual embedded message rather than accepting fallback
as evidence; add an explicit `fluent-syntax` dev dependency only if this
cross-crate test needs to parse the catalogue itself. Render each identifier
with a real `FluentLocalizer` and representative arguments; require no
formatting issues and nonempty output. Exercise consumer overrides, en-US
fallback from an incomplete locale, and unchanged stock errors with
`NoOpLocalizer`.

Use real clap parsing to produce each reachable parser error and assert its
kind before testing the translation. Use explicit `Error::raw` constructions for
`Io` and `Format`, which need no argv parser reproducer. Test context-free
errors as well: never emit unresolved variables or lose the original diagnostic
on a missing-argument formatting failure. Keep required-context translations on
the existing fallback path when information is absent. Prefer context-free new
strings when clap cannot supply a stable variable contract. Inventory and
record each new string's variables before implementing it.

Use `insta` snapshots for the finite, colour-disabled rendered error matrix,
including the existing usage tail. Snapshot review must be paired with semantic
assertions for kind and selected identifier. Delete one FTL message and alter
one mapping as negative controls; direct catalogue and override tests must fail
even if fallback happens to look like valid English.

### V3: display-only and CLI integration

Use a recording localizer that would return conspicuous replacement text. For
all three display variants, assert zero lookups, unchanged text, kind, exit
code, stream selection, and context. Include both raw unit witnesses and real
clap help/version/missing-input paths. This exposes the existing bug in the
third variant instead of testing pass-through with a no-op localizer.

Extend `localizer.feature` with these scenarios and register their steps:

```gherkin
Feature: Complete clap error localization
  Scenario: A newly covered parser error is translated
    Given a localized command requiring equals for its option
    When I parse that option without equals
    Then the error kind is NoEquals
    And the en-US no-equals translation is rendered

  Scenario: Missing-input help remains clap output
    Given a localized command showing help when arguments are absent
    When I parse no arguments
    Then the error kind is DisplayHelpOnMissingArgumentOrSubcommand
    And the localizer is not called
    And the output and exit status equal stock clap

  Scenario: An unavailable override retains usable English
    Given an incomplete locale and the embedded en-US catalogue
    When I trigger a newly covered parser error
    Then the embedded en-US translation is rendered without formatting errors
```

Add a small subprocess fixture in `tests/fixtures/clap_error_matrix/` and a
runner `ortho_config/tests/clap_error_cli.rs` to exercise stdout, stderr, and
exit status for help, version, missing-input help, and a translated parser
error. Keep fixture compilation sequential and outside `/tmp`; inject locale
and colour settings through the child process rather than mutate global env.

### V4: publication identity, source inventory, and freshness

Implement the publication check as a test-only gate, not a build script. Read
the root workspace `Cargo.lock` and select the unique locked `clap` package
used by `ortho_config` as a normal production dependency for the configured
target and features. Verify its package version, source identity, and checksum
against the lock entry. Follow the resolved `clap` → `clap_builder` normal
dependency edge and require one unambiguous `clap_builder` package identity.
Cross-check both package IDs and the edge with workspace
`cargo metadata --locked --offline` for that same target/features selection.
Reject lock/metadata disagreement, source override, multiple candidates,
missing edges, unexpected dependency kinds, or unsupported identities. For the
supported registry identity, use metadata's `manifest_path` to locate the exact
source defining `ErrorKind`; do not infer the path from registry directory
names.

Parse the enum with `syn` and count all top-level variants without assigning
meaning to any of them. Audit attributes and cfg conditions for the supported
source. If the inventory's compiled shape cannot be established exhaustively,
fail closed and require an explicit source-support decision. Use `proptest` on
the implemented parser: adding a variant adds one, while declaration order,
comments, and discriminants do not change the count; malformed input fails, and
unsupported conditional declarations fail closed. Record generator acceptance
and classification so every relevant case is exercised. Do not filter away
declaration forms relevant to the supported source.

Keep `CLAP_ERROR_KIND_COUNT` as a reviewed test constant associated with the
allow-listed package identity. The gate independently requires the parsed
source count to equal that constant. In the matrix test, compile
`static_assertions::const_assert_eq!(CLAP_ERROR_IDS.len(),
CLAP_ERROR_KIND_COUNT)`.
Thus source growth fails the publication gate until reviewed; after the
constant is updated, a matrix omission or extra row fails the const assertion.
The assertion does not parse source or detect upstream growth by itself.

Negative controls must prove the checks are live: alter the supported identity
checksum/source or facade edge and require identity validation to fail; supply
an unknown identity and require a fail-closed diagnostic; alter only the parsed
source count and require the publication test to fail against the reviewed
constant; update the constant without the matrix and require compile failure;
and introduce a duplicate plus omission with unchanged length and require the
semantic inventory test to fail. Restore all controls before the final gates.
The gate validates this repository's publication graph only; consumer
end-to-end tests continue to verify observable behaviour, not a downstream
dependency-identity guarantee.

## Plan of work and milestones

### M0: establish the original identity-manifest feasibility

M0 tested the proposed build-script identity resolver against workspace,
external path, and unpacked packaged consumption. Preserve its evidence and
historical probe commands below. The experiment found the build script could
not establish the external consumer's governing lock and compiled facade edge.
M0 therefore ended the original mechanism at its stop condition. It did not
implement a fallback or feature code. Its acceptance result is a documented
no-go for the original design, not a go for the feature.

#### M0 outcome (2026-11-09): original mechanism stopped; evidence retained

The build-time identity contract holds for our own workspace build and for no
other consumption form. A dependency's build script cannot observe its
dependent's dependency resolution, and the Cargo team treats the reverse
direction as out of scope: "we do not want to allow side-banned communication
between dependencies and dependents"
([rust-lang/cargo#3946](https://github.com/rust-lang/cargo/issues/3946),
2025-08-26). There is no `CARGO_WORKSPACE_DIR`.

Evidence came from a temporary probe build script, since removed, and from
disposable consumers under `target/m0/`:

| Consumption form           | Governing lock reachable | Observed                                                                                                                                                                                                                                                             |
| -------------------------- | ------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Workspace build            | Yes                      | `CARGO_MANIFEST_DIR=<worktree>/ortho_config`; the walk-up finds `<worktree>/Cargo.lock`, which does govern the build.                                                                                                                                                |
| External path consumer     | No                       | `CARGO_MANIFEST_DIR` still resolves inside our checkout, so the walk-up binds *our* workspace lock, not the consumer's lock.                                                                                                                                         |
| Unpacked packaged consumer | No                       | An adjacent publish-time `Cargo.lock` exists (80,043 bytes, 332 packages, including dev-only `trybuild`, `proptest`, `cargo_metadata`, `process-wrap`, and `insta`), while the consumer's governing lock is a different file (32,629 bytes, none of those packages). |

Four routes to the compiled identity were each closed:

- `DEP_*` bridge: none. `clap` and `clap_builder` declare no `links`, and the
  probe observed no `DEP_` variable of any kind.
- Target-directory introspection: at build-script time the target directory
  names no `clap` package. The build-script unit's fingerprint carries
  `deps: []`; the unit that does list `clap` is written only after our build
  script runs, and records a numeric package-id hash with no version, source,
  or checksum.
- `OUT_DIR` ancestry: this does reach the consumer's target directory, and one
  level further reaches the consumer's own lock, but the layout is not
  contractual and breaks under `CARGO_TARGET_DIR`, `--target-dir`, and
  `build.target-dir`
  ([rust-lang/cargo#9661](https://github.com/rust-lang/cargo/issues/9661)).
  Tools that do this describe it as guessing, not resolving.
- `cargo metadata` from the build script: since Cargo 1.84 a library package
  ships its own lock, so the call honours that publish-time lock, can require
  the network, and can resolve versions the consumer never compiles
  ([rust-lang/cargo#15272](https://github.com/rust-lang/cargo/issues/15272)).

Renamed dependencies, feature selection, target-specific edges, multiple `clap`
versions, and source overrides were not exercised: the decisive failure occurs
earlier, because no governing lock is reachable at all, so those sub-cases
cannot change the verdict.

This satisfied the original tolerance trigger, "the active dependency source
cannot be identified without guessing", and ruled out the original build-time
mechanism. The revised decision accepts a workspace publication gate with an
explicitly limited guarantee. No feature code was written.

**Upstream design impact.** Design §6.1.1 requires a build-time check binding
the count to the resolved `clap_builder` identity and to the compiled `clap`
facade edge. That requirement rests on an assumption Cargo does not support for
consumers, so §6.1.1 needs amendment whichever option is accepted. The public
surface in §6.2, the enum and the constant, is unaffected.

**Decision and rejected options.** At the user's request, this revision selects
the recommended option: move identity binding to the pre-publication workspace
test gate. Read the workspace `Cargo.lock` for package identity and edge;
cross-check with `cargo metadata --locked --offline` (M0 observed exit 0,
`clap` 4.6.7, `clap_builder` 4.6.7, the facade edge, and a `manifest_path` into
the resolved source); count source variants with `syn`; and compare with a
reviewed identity-specific test constant. Keep `const_assert_eq!` for matrix
length versus that constant. This retains total-count coverage and fail-closed
publication checks without claiming downstream consumer rejection. It removes
`build.rs`, `rustc-env`, `OUT_DIR` count output, and build-time identity
resolution.

The following alternatives remain rejected:

1. Emit nothing outside a workspace build. This creates the consumer escape
   hatch the original tolerance forbade and leaves downstream checking vacuous.
2. Ask clap upstream for a version constant or a `links` key. Neither is
   available in the observed API and this task cannot add it.
3. Publish a bridge crate declaring `links`. Its build script is equally blind
   to its dependent's resolution, so the value would be a hard-coded literal.

Recipes, kept out of the product tree:

```bash
# Workspace build: add a probe build script, then
cargo build -p ortho_config
# and read target/debug/build/ortho_config-*/stderr.

# External path consumer: standalone `[workspace]` package under target/m0/
# with `ortho_config = { path = "<worktree>/ortho_config" }`, then
cargo build --offline --manifest-path target/m0/path-consumer/Cargo.toml

# Packaged consumer: package, extract outside the workspace, consume the
# unpacked archive (a checkout path dependency is not equivalent).
cargo package -p ortho_config --allow-dirty --no-verify
tar xzf target/package/ortho_config-0.10.0.crate -C target/m0/unpacked
cargo build --offline --manifest-path target/m0/pkg-consumer/Cargo.toml
```

#### Selected mechanism handoff

At the user's request, this revision selects the pre-publication gate. Before
feature code, perform M0.1: amend `docs/cli-localization-design.md` §6.1.1 and
record the substantive change in an ADR; reconcile any roadmap wording that
implies consumer-side failure; and update this ExecPlan's conformance links.
The selected mechanism limits identity assurance to the repository's configured
publication graph. It does not require a consumer to run our test gate.

### M1: canonical matrix and executable translations

First add failing public matrix, catalogue, sentinel, and override tests.
Record the expected red result, then define the enum and matrix in a focused
`ortho_config/src/localizer/clap_error_ids.rs` module and expose both public
paths. Add ten en-US strings, including `clap-error-invalid-subcommand`. The
other nine new identifiers use the existing kebab naming convention. Preserve
`clap-error-missing-argument`, `clap-error-unknown-argument`,
`clap-error-invalid-value`, and `clap-error-missing-subcommand` exactly.

Make `clap_error.rs` consult this matrix; sentinel rows return immediately.
Keep unknown-kind fallback and existing rendered-tail behaviour. Avoid the
rich-context redesign of 11.2.2. Expand context extraction only where a new
message requires information actually supplied by clap, with tests for absent
context. Add the BDD and CLI cases from V3 and snapshots from V2. Add API
documentation and consumer guidance alongside the behaviour change.

Acceptance E1 is all V1–V3 tests passing, red evidence retained in this plan,
all ordinary gates green, and unchanged existing-identifier override tests.
Review R1/R2 conformance and upstream assumptions before committing. The
publication inventory check remains for M2. Recovery is to fix forward or
revert this atomic milestone, without adding compatibility shims.

### M2: pre-publication inventory gate and compile-time matrix assertion

After completing M0.1, add a test-only `ortho_config` publication gate. The
implementation must read the workspace lock, identify the selected production
`clap` package and normal facade edge, and confirm both against
`cargo metadata --locked --offline` using the configured target/features. Check
version, source, and checksum against the locked supported identity. Follow the
metadata-resolved `clap` dependency edge to exactly one `clap_builder`, resolve
its `manifest_path`, and use `syn` to count every top-level `ErrorKind`
variant. Do not read consumer locks or pretend to reject consumer builds. Fail
closed before publishing for unknown identities, altered sources, checksum or
edge mismatches, ambiguous candidates, metadata disagreement, and unaudited cfg
shapes. Do not add `build.rs`, `rustc-env`, `OUT_DIR` artefacts, or generated
build outputs for this check.

Keep the supported identity and reviewed total in the test as explicit data.
The gate compares its parsed source count to the reviewed count at test time.
Use
`static_assertions::const_assert_eq!(CLAP_ERROR_IDS.len(),
CLAP_ERROR_KIND_COUNT)`
to check the matrix against that reviewed constant at compile time. The
test-time parsed value cannot initialize the Rust const. A new source variant
therefore fails the publication gate until reviewed; after the count is
intentionally updated, a missing or extra matrix row fails the const assertion.
Unknown identities fail our publication gate only; no consumer build rejection
is promised.

Add durable fixtures for supported and unsupported lock/source identities, the
`clap` facade edge, variant-count drift, and matrix drift. Require each
negative control to fail for its stated reason; restore all mutations before
running gates. Acceptance E2 requires the supported workspace graph to pass,
unknown or mismatched identities to fail closed, source-count drift to fail
test-time comparison, matrix length drift to fail the const assertion, and
semantic tests to reject duplicate-plus-omission errors. Include an explicit
rerun/freshness check if the gate caches parsed results; otherwise do not add
cache invalidation machinery. No support code classifies display-only variants.
Commit after a conformance review of revised R3.

### M3: reconcile documentation and complete delivery

Update `docs/users-guide.md` with matrix enumeration, override IDs, sentinel
handling, and the missing-input help change. Update `docs/developers-guide.md`
with publication-gate ownership, prerequisites, troubleshooting, and the
procedure when clap adds a variant. M0.1 must update §6.1.1 of the localization
design to state the supported workspace-only guarantee and its limits, and
record the deviation in an ADR linked from the design and contents. Use
`docs/design.md` for the component boundary where appropriate. Do not advertise
deferred APIs or consumer-side identity rejection.

Run all ordinary gates, documentation gates, focused integration tests, and new
executable doctests. Reconcile all R1–R3 evidence and upstream decisions. Only
when the feature is complete mark roadmap 11.2.1 `done` in the existing
checkbox convention. Use the `mapsplice` skill for that structural roadmap
edit. The planning PR must leave its checkbox open. Update this plan's status
and retrospective, then gate and commit the final milestone.

## Concrete steps and acceptance commands

Run from the repository root. Before each major milestone run the relevant
focused suites to establish the baseline. During its red stage run the newly
added test before production edits and record the expected failure. After
green, repeat the focused test, then the full gates sequentially. Do not
interpret a filtered run with zero tests as success.

```bash
cargo test -p ortho_config --test clap_error_matrix
cargo test -p ortho_config --test clap_error_translations
cargo test -p ortho_config --test clap_error_cli
cargo test -p ortho_config --test rstest_bdd
cargo test -p ortho_config --test clap_error_coverage --locked --offline
cargo test -p ortho_config --doc
```

New target commands become available in their named milestones. Their expected
result is a nonzero executed test count, all named cases passing, and no
ignored failures. Keep seed/failure records for property tests. Record the gate
fixture commands and exact expected diagnostics in M2 when the test target is
implemented; M0 historical probe commands are retained in the outcome above.

Use the canonical Make targets, not a reduced substitute. The live Makefile
runs rustdoc, Clippy, and Whitaker for lint; test includes all-feature Rust
coverage and Python tests. Capture every command's true status using pipefail:

```bash
set -o pipefail
make check-fmt 2>&1 | tee /tmp/check-fmt-ortho-config-11-2-1.out
make test 2>&1 | tee /tmp/test-ortho-config-11-2-1.out
make typecheck 2>&1 | tee /tmp/typecheck-ortho-config-11-2-1.out
make lint 2>&1 | tee /tmp/lint-ortho-config-11-2-1.out
```

Run these as separate sequential invocations and stop on failure. After
Markdown edits run `make fmt`, inspect for unrelated formatter changes, then run
`make check-fmt`, `make markdownlint`, and `make nixie` with separate logs. Do
not hand-edit generated spelling configuration. Planning-only delivery requires
these documentation gates; Rust implementation gates apply to M0–M3 whenever
code is introduced and to every major implementation milestone.

## Interfaces and dependencies

The new public shape, also re-exported from the crate root, is:

```rust
#[non_exhaustive]
pub enum ClapErrorTranslation {
    Translated(&'static str),
    DisplayOnly,
}

pub const CLAP_ERROR_IDS: &[(clap::error::ErrorKind, ClapErrorTranslation)];
```

The declaration above specifies the constant's type; its actual definition must
supply every row. The publication test should use `cargo_metadata` to validate
the workspace production facade edge and `syn` to count variants from the
resolved package source. Both are test-only; neither participates in a build
script. Keep the reviewed supported identity/count beside the matrix test and
use `static_assertions` there for matrix-length comparison. Reuse workspace
versions compatible with Rust 1.89 and caret requirements. Existing dev
dependencies already include `rstest`, `rstest-bdd`, `googletest`,
`pretty_assertions`, `insta`, and `proptest`. No solver dependency is planned.

## Idempotence and recovery

Keep scratch fixtures under a task-specific `target/` directory and logs under
`/tmp`. Never modify the shared cached clap sources for negative controls; copy
fixtures and apply local patches there. Preserve users' unrelated edits. After
any interruption inspect Git status, fixture paths, logs, and this plan before
resuming. Remove deliberate mutations before final gates. Each passing
milestone is a rollback point; revert its commit rather than resetting shared
history. Do not rerun a failed gate until its cited log has been inspected and
the cause fixed or an infrastructure condition has demonstrably changed.

## Artefacts and notes

External contracts checked through Firecrawl on 2026-10-14:

- [clap_builder 4.6.7 ErrorKind](https://docs.rs/clap_builder/4.6.7/clap_builder/error/enum.ErrorKind.html):
  seventeen declared variants, with a non-exhaustive public enum.
- [Cargo metadata](https://doc.rust-lang.org/cargo/commands/cargo-metadata.html):
  package IDs, resolved edges, manifest paths, and locked/offline behaviour.
  `--no-deps` cannot provide the required dependency graph.
- [Cargo build scripts](https://doc.rust-lang.org/cargo/reference/build-scripts.html):
  historical M0 context for the rejected build-time mechanism. These contracts
  do not prove a dependency's consumer graph identity.

Wyvern evidence was exchanged using context packs `pk_nry25fav` and
`pk_n7jcfn3g`, plus documentation pack `pk_qmi5dgej`; this document contains
the durable decisions and needs no pack to execute. Expert review covered
Pandalump (architecture), Wafflecat (alternatives), Telefono (contracts),
Dinolump (maintenance), Buzzy Bee (build operations), and Doggylump (failure
handling). All actionable findings were incorporated: renamed dependencies and
target/feature cases; tracked fixture recipes; actual packaged consumer builds;
environment invalidation; actionable failures; and source-growth controls. The
2026-11-08 revision supersedes the original growth control with separate
unsupported-identity and supported-manifest-count controls. Implementation
feasibility remains subject to M0. Record validation receipts in the PR; keep
it draft and include its branch-wise plan link and the Lody session link in a
final References section.

Revision note (2026-10-14): initial plan records contracts before
implementation, adds the omitted variant, and makes exact-source feasibility an
explicit gate.

Revision note (2026-10-14): expert review strengthened M0 and M2 acceptance
evidence without widening the requested public API or changing the gate.

[dispatch]: ../clap-dispatch-and-ortho-config-integration.md
[injection]: ../reliable-testing-in-rust-via-dependency-injection.md
[complexity]: ../complexity-antipatterns-and-refactoring-strategies.md

Revision note (2026-11-08): reconcile PR #651 tooling and the current identity
manifest contract, preserve PR #617 runtime boundaries, and retain the explicit
implementation approval gate.

Revision note (2026-11-09): temporarily base the plan on PR #664 to inherit the
nested Cargo timeout fix; record the parent boundary and the implementing
agent's return-to-main procedure after that PR merges.

Revision note (2026-11-09): record M0's evidence that the approved consumer
build-time identity binding is unavailable, select the pre-publication
workspace gate at the user's request, and replace build-script milestones with
a test-time source inventory comparison plus a matrix-versus-reviewed-count
const assertion. The implementor must reconcile §6.1.1 and the roadmap and
record the choice in an ADR before feature implementation. The guarantee covers
the configured workspace publication graph only.

Revision note (2026-11-21): resolve a built-in derive name through its module's
explicit `use` bindings, refuse a built-in derive whose name one of them
rebinds, record the two refusal fixtures and the two declaration classes that
evidence it, and move the header's status to one permitted bare value. The
change narrows what the publication gate accepts; it does not alter the matrix,
the runtime consultation, or the reviewed total.

Revision note (2026-11-21): replay the branch onto `origin/main` `1c6faeb7`,
the landing of PR #589, and renumber the gate ADR to 0026 because main
published ADR-0022 through ADR-0025. The replay changes no gate behaviour: it
preserves both sides' documentation intent at each conflict, keeps the reviewed
count and the matrix untouched, and records why the test lane was certified
target-by-target under host saturation.

Revision note (2026-11-23): replay once more onto `origin/main` `6ec295f4`
after main advanced by seven commits during the Round-22 gates. The only
conflict is the `## Unreleased` add/add pair in `CHANGELOG.md`, resolved by
keeping one section with both sides' subsections; no source file changes.

Revision note (2026-11-24): keep every explicit `use` root bound to a name and
trust a built-in derive name only when all of them are compiler roots. A type
import of the same spelling no longer hides a procedural import in the other
namespace; the reviewed count and the runtime consultation are unchanged.

Revision note (2026-11-25): make a `crate::`-rooted binding of the inventory
name a closed allow-list holding the resolved source's single path, because
approximating module scope resolution left one shape per review round. Also
count `extern crate … as` aliases among the names that void a reviewed glob
root.

Revision note (2026-11-24): refuse an inventory name bound outside the crate,
including an absolute path and an unreviewed external glob, while keeping the
reviewed `pub use kind::ErrorKind;`, the crate-rooted
`use crate::error::ErrorKind;` and the reviewed `pub use anstyle::*;` accepted.
The real resolved source is the control for that boundary.

Revision note (2026-11-24): refuse every non-enum binding of the name
`ErrorKind` — a renamed re-export, a type alias, or a struct, union, trait or
module under that name — so the exported name cannot lead to an inventory the
walk does not count. The reviewed plain re-export keeps the declaration and the
export the same item, so the resolved source and the reviewed total are
unchanged.
