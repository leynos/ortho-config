# Prepare the v0.12.0 user documentation

This ExecPlan (execution plan) records the release documentation audit,
verification evidence, and pull request delivery.

Status: IN PROGRESS (validated locally, PR delivery pending)

Branch: `v0-12-0-release-prep`

Roadmap item: release preparation for the delivered items in
[the roadmap](../roadmap.md), including 6.3.2, 7.2.3, 7.3.1, 8.3.2 and 9.1.2.

## Purpose / big picture

A newcomer should find a copyable CLI in the README, see where to add a file or
an environment override, then find the guide for the next task. A maintainer
moving from v0.11.0 should be able to tell whether a source, configuration,
diagnostic, or generated-output change affects their application, and find a
tested adoption path. The examples should exercise the released APIs using the
text readers actually copy.

## Constraints

- Limit release changes to public documentation, its indexes and changelog,
  example contracts and test support, and the coordinated version bump.
  Preserve production behaviour, workspace dependencies, and historical
  examples that deliberately pin earlier releases.
- Follow [the documentation style guide](../documentation-style-guide.md),
  `AGENTS.md`, and the df12 README skill. Keep the current migration filename,
  which matches the versioned guides alongside it.
- Use the existing Netsuke-style marker and scenario harness. Retain direct
  coverage of the published fence text and the repository's quality gates.
- Use `lading` for the version bump. Use normal GitHub authentication for PR
  lifecycle operations and the authorized tokens and queue on `rohga.df12.net`
  where the PR babysitting skill calls for them.
- The requested endpoint is PR equilibrium. Publishing crates and tagging
  the release are separate operations.

## Tolerances (exception triggers)

The v0.9.0 documentation plan budgeted a broad rewrite and a new harness. This
work reuses the current harness and the existing three documents. The lading
dry run accounts for 12 manifests, three documentation files and one lockfile
before the audit edits. The initial cap was 23 changed files excluding
ExecPlans. Decision D3 accepts a 27-file candidate with separate net addition
ceilings of 220 lines of Rust tests and support, 100 lines of configuration,
and 350 lines of documentation. The original estimate used `0fa57cc2`. At the
current PR base, measure with `git diff --numstat d36034b6 HEAD` after
committing all intended changes. If the PR is rebased again, use the new
published base. Count Rust and executable test tooling as code, TOML and
lockfiles as configuration, and Markdown as documentation. Exclude
`docs/execplans/` from all counts. Revisit scope if those bounds, the 400-line
per-code-file limit, or the production interface boundary would be crossed.

## Risks

- Release entries may describe work that landed after the previous tag or
  appeared early in the previous release notes. Impact and likelihood are high.
  Compare tagged source, current implementation and emitted output before
  assigning migration work.
- Installation examples point to a release that may still be unpublished.
  Impact and likelihood are high. Validate the published dependency
  declarations and reuse local workspace crate paths in executable tests.
- Nested Cargo runs may need warming and separate target roots. Impact is
  medium and likelihood is high in a fresh worktree. Use the Makefile's warm-up
  and package boundary preparation and retain diagnostic logs.
- Review may be rate-limited. Impact is medium and likelihood is high. Check
  review state on the published head and use the live Rohga queue when the
  skill's dispatch condition is met.

## Progress

- [x] (2026-11-29 18:08Z) Inspected the baseline, previous tag, documentation
  harness, Netsuke reference, lading preview, and Rohga review routing.
- [x] (2026-11-29) Obtained user approval for the ExecPlan.
- [x] (2026-11-29) M1: Audited and remediated the guides. All four
  documentation example test targets passed.
- [x] (2026-11-29) M2: Ran lading, verified all 11 workspace package
  versions and the lockfile, and passed the release preparation gates.
- [ ] M3: Publish and reconcile the pull request through equilibrium.

## Surprises & discoveries

- The root README already uses the same badge form as Netsuke, with the
  canonical `ortho_config` crate name. The repository already adopted Netsuke's
  marker and registry pattern. The v0.12.0 migration guide and its two fences
  are outside that registry.
- The migration guide's isolation-only summary predates changes in required
  value reporting, the typed subcommand loader bounds, and agent-context
  metadata. These need an audience-specific compatibility audit.
- The local base matches remote `main` at `0fa57cc2`. No release-prep PR
  exists. Rohga's lifecycle identity and queue responded to read-only checks.

## Decision log

- D1. Extend the existing documented-example registry and scenario runners.
  Netsuke at `865ca23ae` and OrthoConfig's v0.9.0 plan use the same approach.
- D2. Keep reusable examples in the user's guide and link to them from the
  migration guide. This gives readers one maintained copy of each worked flow
  while allowing separate before-and-after migration examples.

- D3. The 27-file candidate exceeds the initial 23-file estimate. The audit
  moved features attributed to the wrong release into the v0.12.0 notes and
  added executable checks for examples the registry already listed. The user
  directed committing the outstanding candidate after the quality gates. That
  direction accepts the existing file count for this commit.

## Conformance basis

The release comparison is `v0.11.0..0fa57cc2`. The
[documentation index](../contents.md) and
[repository layout](../repository-layout.md) identify the guide and test
owners. ADR-0023 through ADR-0027 and delivered roadmap entries locate the
output, diagnostics, profile disclosure and locale contracts. Source and tests
determine the shipped contract when a roadmap or changelog describes a
different state. The user request supplies the release version, badge
reference, teaching and example requirements, and PR equilibrium condition.

- M1 covers the first-run journey, topic discovery, release compatibility,
  badge and example coverage.
- M2 covers workspace and lockfile version consistency and validation.
- M3 covers the published GitHub diff, applicable checks and review closure.

## Plan of work

### M1. Audit the release and prove the examples

Walk the source and executable changes since the previous tag in `ortho_config`,
`ortho_l10n`, `ortho_config_macros`, and `cargo-orthohelp`. Account for
changed Rust construction and bounds, runtime diagnostics, configuration and
bridge inputs, generated metadata and locale selection. Cross-reference the
affected sections of the user's guide and fix migration summaries in the
README, user's guide and documentation index. Reconcile release notes where
comparison against the tag exposes inaccurate dating or missing user-visible
changes. Keep the README's first successful run near the top and route advanced
examples through task-oriented guide links.

Update the registered documents in
`ortho_config/tests/documentation_examples/mod.rs` and its identifier
inventory. Add migration checks in
`ortho_config/tests/documentation_installation_tests.rs`; first demonstrate the
missing marker or example fails. Keep compile-and-run, transcript, and schema
checks with the existing scenario owners. Check each retained example against
its assertion and strengthen checks where they only match copied text. If a
shell command needs a third-party service or platform, exercise the
repository-owned contract in the existing test fixture and state the remaining
external dependency in the execution record.

### M2. Move to the target version and validate

Run `lading bump --rebuild-lockfiles 0.12.0` at the workspace root. Check the
resulting diff and locked Cargo metadata, including the version of each
publishable member and internal dependency requirements. Reconcile any guide
links or historical version examples affected by the bump. Run the verification
commands below, inspect the full diff, and keep formatting changes within the
audited files.

### M3. Publish and reconcile the candidate

Commit validated changes and create a draft against the live base using the PR
creation skill. Link this plan and relevant release references in the PR body.
Follow the PR babysitting skill on the published head through hosted checks,
applicable assessments, readiness, formal review, and review thread
reconciliation. Capture the head, base, check conclusions and review
dispositions. Edits prompted by review return to the focused and applicable
full checks before another push.

## Verification plan

The invariants are finite: each published fence has a unique marker and a
meaningful check, the first-run journey produces the claimed output, and the
version in current installation instructions agrees with locked Cargo metadata.
The migration guide must distinguish exposure to compatibility changes from
elective adoption. No production interface or proof obligation is introduced by
this release-preparation work.

- M1. Run `make test-warmup`, then run these targets with the same
  Cargo configuration as the workspace gate.

  ```sh
  cargo test -p ortho_config --all-features \
    --test documentation_examples_loader_tests \
    --test documentation_examples_tests \
    --test documentation_examples_rust_tests \
    --test documentation_installation_tests
  ```

  Require the inventory, Rust build and runtime flows, transcript comparisons,
  and manifest checks to pass. An unmarked fence and a wrong migration version
  must each fail their respective checks. Run the cargo-orthohelp contracts
  through `make test` for snippets that reach the binary.
- M2. Run `cargo metadata --locked --no-deps --format-version 1`,
  `make fmt`, `make check-fmt`, `make typecheck`, `make lint`, `make test`,
  `make markdownlint`, `make nixie`, and `git diff --check`. Verify relative
  links and heading anchors, and confirm the badge image and link use the
  canonical crate identifier. Inspect the final diff against every release
  delta covered by the guide.
- M3. Verify the remote PR identifies the same candidate as the validated
  commit. Read hosted check results and every review surface. A summary on an
  older head or a review skipped for rate limiting cannot satisfy this
  requirement.

Cargo and its locked dependency cache supply the compiler and packages for
local example tests. GitHub, crates.io and the CodeRabbit queue remain external
services. Example tests establish repository behaviour within their published
inputs and do not establish external service availability.

Proposed acceptance scenarios belong in the existing Rust example targets.
Given a new CLI and a guide configuration file, when environment and CLI
options set the same field, then the documented highest-priority value wins.
Given a consumer manifest from v0.11.0, when its documented dependency changes
to v0.12.0, then the dependency name and feature settings are preserved. Given
a migration fence without its marker, when the registry loads the guide, then
it rejects the incomplete inventory.

## Outcomes & retrospective

The migration manifest test failed as expected before the new guide was
registered. The four focused targets then passed with 116 tests and 13 ignored.
Formatting, lint, type-checking, Markdown, spelling, and Mermaid validation
passed. The full workspace test passed, including the Rust and Python suites.
Hosted checks and review reconciliation remain pending.

Revision note (2026-11-29). Recorded the audit findings, successful gates and
the disposition of the file-count exception. The remaining work is PR delivery.

Revision note (2026-11-29). The hosted completeness assessment identified two
gaps. The historical v0.11.0 guide now distinguishes old JSON decoding from the
renderer key present in generated agent context. The first-run scenario now
uses three distinct values for the same port and checks both the
environment-over-file and flag-over-environment outcomes.

Revision note (2026-11-29). The negative checks in an isolated checkout failed
for a wrong migration version and a missing fence marker. Both checks passed
after restoring the published guide. Formal review identified an outdated test
registry inventory in the developer's guide. The review repair adds that file
to the delivery scope and describes the registry, migration checks and runtime
flows for contributors.

Revision note (2026-11-30). Rebased the release branch onto `de5da700`. The
release notes and migration guide carry forward upstream changes to nested
environment keys, localized subcommand diagnostics and the roff escaping API.
The existing upstream example identifiers are preserved. Validate the new
candidate before merging, then tag the squash commit and publish the workspace
crates and GitHub release from that tag.

Revision note (2026-12-01). Rebased again onto `99144015`. The upgrade checks
now point to the landed Windows path, inheritance-depth and nested CLI
sections. The release notes also cover the per-field environment parser and
link to its executable example. Measure the final PR scope and record the
review dispositions against this base and the published head.

Revision note (2026-12-01). Rebased onto `32c95519` and documented how an
explicit CLI value equal to the default and a higher layer's alternate Serde
spelling now take precedence.

Revision note (2026-12-01). Formal review prompted restoration of the README
Cargo derive tutorial and both executable example contracts. The PR scope
returns to 27 files excluding this plan.

Revision note (2026-12-01). Rebased onto `bce68e91` and included the `CsvEnv`
telemetry contract in the release notes.

Revision note (2026-12-01). Rebased onto `1121957a`. Use the Lading revision
pinned by the Makefile and run `make test-bump-confinement` alongside the
release preparation gates.

Revision note (2026-12-01). Rebased onto `d36034b6` and documented the required
failure for an explicit configuration selector.
