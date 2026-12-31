# 11.2.2 Preserve Clap diagnostics through supported localization APIs

Status: DRAFT (awaiting explicit owner approval)

Branch: `11-2-2-preserve-localized-clap-diagnostics`

## Purpose / big picture

A caller who mistypes `demo --colur` should see a translated explanation, the
suggested spelling `--colour` and the same styled usage as in Clap. A program
handling the error should still be able to inspect the suggestion and decide
where to print it. Today the translated string can look convincing even after
the error has lost its structured data.

## Conformance basis

At `7a832d246574dd2c4bf263babcd4a3ca005cf751`, [the roadmap](../roadmap.md)
checks off 11.2.1 (the English matrix and coverage gate). Leave that work
intact. Task 11.2.2 remains open.
[CLI design §6.4](../cli-localization-design.md) and
[RFC 0005 C1](../rfcs/rfc-0005-localization-catalogue-and-cli-contracts.md)
supply the fidelity requirements for M1 and the acceptance cases for M2.
[Proposed ADR 0032](../adrs/adr-0032-phase-11-localization-reference-model.md)
and [RFC 0004](../rfcs/rfc-0004-localization-lifecycle-and-composition.md)
inform ownership. These proposals grant no release authority. No separate terms
of reference govern this slice.

## Context and orientation

Start with [contents](../contents.md), [layout](../repository-layout.md) and
[design](../design.md). In `ortho_config/src/localizer/clap_error.rs`,
`localize_clap_error_with_command` translates the first line, retains a
rendered tail and constructs `ClapError::raw`. The optional command cannot
restore the discarded data. Trace both `localize_clap_error` and the cloneable
closure from `clap_error_formatter` through this path.

In `ortho_config/src/localizer/clap_command/parse.rs`,
`parse_localized_command` already maps both failure exits. It parses native
arguments using a mutable command, then calls `P::from_arg_matches` and
attaches the command to conversion errors. Its result carries either
`(P, ArgMatches)` or `clap::Error`. Check `LocalizedParse` and callers before
changing the shared operation. Adding another outer translation risks
processing an error twice.

Reuse `ortho_config/src/localizer/tests.rs` and
`ortho_config/tests/support/clap_error_rendering.rs` for baseline examples.
Check `ortho_config/tests/clap_error_matrix.rs` and
`ortho_config/tests/clap_error_coverage.rs` independently. A passing tail
comparison or matrix count cannot establish structured fidelity. No comparable
history of budget revisions was established. Recheck the survey at approval
before fixing implementation budgets.

## Constraints

Keep the parse-time localizer and command fixed for each operation. Introduce
no global or thread-local state. Preserve the public helpers, their signatures,
feature availability and existing overrides. Leave application vocabulary,
locale negotiation, configuration discovery, layer precedence, domain errors,
process exit policy and downstream workarounds with applications.

11.2.3 owns reporting and fallback observability. 11.2.4 depends on this
experiment and owns the optional generic formatter. 11.2.5 independently owns
matrix identity, coverage and reclassification. Leave those tasks, the bridge,
catalogue expansion, lifecycle work and 11.7 consumer trials outside this
change. No deprecation, removal date, release or dependency upgrade is implied.

## Verification plan

### Abstract model and obligations

For fixed command settings, native arguments and translation snapshot, take an
independent stock run as the reference. Model the result as success, parse stop
or conversion stop. A stop carries a diagnostic with an inspectable payload and
a presentation. Only the translated prose may vary.

1. **Routing.** Success retains the value and matches. A parse stop precludes
   conversion. A conversion stop follows exactly one successful parse. Each
   eligible failure passes through one localization decision before return.
   Display-only results bypass translation. Rendering later makes no lookup.
2. **Fidelity.** The payload projects to the same kind, typed source chain,
   context keys, typed values, ordering within lists, counts and suggestions.
   Preserve usage, style roles, stream and exit code. A validator's specific
   reason appears once. Never infer that it is localized from its language.
3. **Representation.** Absent, present empty scalar, empty list and list with
   one empty entry are distinct. Preserve order and duplicates. Numeric counts
   reach Fluent as numbers. Native input remains native up to the display
   boundary. Require equality to what Clap exposes and independently test raw
   arguments where Clap has already rendered lossy text.
4. **Fallback.** A missing key, failed formatting or unsupported kind leaves
   the original diagnostic usable, including its source. Distinguish a valid
   empty translation from lookup failure. Explicit help and version retain
   their command output without an error headline.

The reasoning to test is that mutually exclusive failure exits give one
decision only if no caller wraps them again, and changing presentation
preserves inspection only if the original data survives the operation. Neither
follows from matching text. Trust the resolved Clap parser and the host's
native argument and pipe conventions only as reference behaviour. Establish
actual witnesses on each host. No claim covers every downstream dependency
resolution.

### Methods and proof decision

M1 compares public representations and rejects misleading controls. M2 checks
routing with counters, fidelity and fallback with named examples and processes,
and representation with generated values. No new unbounded business rule or
bounded safety kernel needs proof. Kani cannot establish real process output
and a Verus model of a formatter would leave the actual dependency unchecked.
Neither is a gate. If a new pure algorithm needs proof, stop and revise the
specification, representation relation, substantive lemmas, production link and
exact verification command before implementation. Retain integration tests and
allow no assumed conclusions or trusted proof bodies.

[formatter]: https://docs.rs/clap_builder/4.6.7/src/clap_builder/error/format.rs.html
[errors]: https://docs.rs/clap_builder/4.6.7/src/clap_builder/error/mod.rs.html
[injection]: ../reliable-testing-in-rust-via-dependency-injection.md
[fixtures]: ../rust-testing-with-rstest-fixtures.md
[doctests]: ../rust-doctest-dry-guide.md
[cli]: ../agent-native-cli-design.md
[generation]: ../cargo-orthohelp-design.md
[dispatch]: ../clap-dispatch-and-ortho-config-integration.md

## Plan of work

### M1. Prototyping milestone for the public error contract

After approval, recheck the roadmap and any overlapping work via CodeGraph.
Stop if delivered or superseded. Confirm the lock and enabled features, then
run the existing tests before changing code.

```sh
cargo tree --locked -p ortho_config --all-features -e features -i clap_builder
cargo test --locked -p ortho_config --all-features --test clap_error_matrix --test clap_error_coverage
```

Expect the workspace's Clap and builder 4.6.7 and green existing tests. On
drift, repeat the source review against the resolved pair. Inspect the public
[formatter][formatter] and [error operations][errors]. Check which data a
formatter can actually access and whether a changed formatter type can cross
the existing return boundary.

Create `ortho_config/tests/clap_diagnostic_probe.rs` as a disposable consumer.
Use identical fresh parses for stock, current helper and candidate. First
require a unique translated headline and preserved typed suggestion from a
misspelt long option. Run the following test and record the failed assertion on
the current path. A compile error or empty test selection supplies no evidence.

```sh
cargo test --locked -p ortho_config --all-features --test clap_diagnostic_probe -- --nocapture
```

Include a negative control inserting `ContextKind::Custom` and calling
`Error::format`. Show that the stock renderer omits the marker. Compare
supported public mutation and formatter selection with the same assertions. Use
a typed validator cause that stock exposes for downcasting, and commands with
suggestions, usage and colour enabled. Establish each positive witness before
comparing it. Compare plain and styled rendering twice after dropping the
localizer. Exercise the process fixture described in M2 here too.

Record, per candidate, the actual return type, preserved fields, plain and
coloured output, status, stream and lookup trace in the design document. Only
select an eager strategy if the marker replaces the original headline once and
every applicable obligation passes. Keep the winning regression cases and
remove exploratory alternatives. If no supported path satisfies both inspection
and output, mark BLOCKED. Present an additive result retaining the original
error alongside owned presentation and an upstream change as options with
caller costs. Obtain an owner decision and record a substantive ADR before
implementing either. Never present a lossy adapter as a pass.

### M2. Integrate the demonstrated path and certify callers

Start with failing public regressions in the proposed integration targets
below. Run each before its fix, after the smallest fix and after cleanup. Use
the approved mechanism at the existing failure exits. Preserve command
attachment on conversion. Keep command-free handling explicit. Reuse existing
extraction and lookup operations where they preserve distinctions. Avoid
parsing rendered English, reconstructing typed causes or cloning error data
merely to satisfy a prototype.

```sh
cargo test --locked -p ortho_config --all-features --lib localizer
cargo test --locked -p ortho_config --all-features --test clap_diagnostics
cargo test --locked -p ortho_config --all-features --test clap_diagnostics_bdd
cargo test --locked -p ortho_config --all-features --test clap_diagnostics_cli
cargo test --locked -p ortho_config --all-features --test clap_error_matrix --test clap_error_coverage
cargo test --locked -p ortho_config --all-features --doc
```

Use `ortho_config/tests/` with each new target name plus `.rs`. Require
non-zero relevant cases and zero failures. Pair a derived parser fixture with
direct facade calls and a hand-written `FromArgMatches` fixture that
deliberately fails on valid matches. Assert conversion counts of zero after
parse failure and one after successful parsing. Exercise each helper, the
cloned closure and the parse entry point separately. Type-check existing caller
signatures and verify the successful value and raw matches together.

Use `rstest` fixtures, `googletest` matchers and `pretty_assertions` diffs.
Inject a recording localizer with a distinct non-English override for each key.
Separate command lookups and fallback attempts from logical diagnostic
decisions. Record typed arguments and the trace before rendering, then check
the trace remains unchanged. Force missing keys and malformed Fluent patterns
through the actual catalogue path as well as testing a no-op localizer.

- Supply `--colur` near `--colour` and `buid` near `build`. Require the
  correct unknown-argument and invalid-subcommand kinds and real suggestions.
- Define conflicting `--quiet --verbose` and repeat a single-use `--port`.
  Check both offending names where present, usage and ordered context.
- Pass `--flag=` to a switch and `--option=` to a value parser rejecting
  empty input. Contrast with omission and a parser accepting an empty value.
  Exercise multi-value count failures and inspect numeric arguments.
- Pass `--port bad` to a typed validator and separately supply an already
  localized custom reason. Reject generic replacement or a doubled prefix. Test
  a conversion-only error containing an option-specific reason.
- Exercise a native path containing an invalid byte on Unix and an unpaired
  surrogate on Windows. Test both an accepting native parser and a rejecting
  text parser. Never round-trip the input through a Rust string.
- Test help, version and missing-input help separately. The matrix test
  treats `DisplayHelpOnMissingArgumentOrSubcommand` as display-only. C1
  requires translation. Recheck the actual matrix at M1. Keep the error exit
  and any existing `clap-error-missing-subcommand` override. If the current
  classification prevents parity, record the gap against 11.2.5 and block that
  claim pending reconciliation.

Generate optional scalar and list contexts with `proptest`, including lists of
zero to eight short strings with empty and repeated entries. Compare publicly
observed contexts and captured arguments with the generated inputs. Keep named
witnesses for every class. Record seeds and class coverage. Temporarily
collapse empty to absent and verify a failure, then restore the correct code.
Sampling makes no exhaustive claim.

### Behaviour and process evidence

Bind `ortho_config/tests/features/clap_diagnostics.feature` to the proposed
`rstest-bdd` target. Extend these scenarios with every named row above.

```gherkin
Feature: Preserve localized Clap diagnostics
  Scenario: A misspelt option has a suggestion
    Given a translated command with a colour option
    When parsing fails on "--colur"
    Then the translated headline occurs once with the original suggestion
    And conversion has not run

  Scenario: Conversion rejects valid matches
    Given a converter with a localized validator reason
    When the parser accepts the arguments and conversion fails
    Then the reason survives once with the original error status
    And rendering again performs no further lookup

  Scenario: Explicit help
    Given a translated command with help enabled
    When the caller requests "--help"
    Then help goes to standard output with status zero and no error lookup
```

For M1 and M2 use a test-only example at
`ortho_config/examples/clap_diagnostic_driver.rs` with stock and candidate
modes selected before passing identical arguments to Clap. Prebuild explicitly
and use the resulting executable from the process tests. Keep the driver
available to `make test` on a clean tree via the established build preparation
step if required. Never invoke Cargo in the running tests.

```sh
cargo build --locked -p ortho_config --all-features --example clap_diagnostic_driver
cargo test --locked -p ortho_config --all-features --test clap_diagnostics_cli
```

Use `assert_cmd` with child-only environment settings and a timeout. Let the
API under test print and exit in the child. Compare both captured streams and
status under forced and disabled colour. Expect ordinary failures on standard
error with status 2, explicit help and version on standard output with status 0
and the other stream empty. Compare fallback and bypass bytes exactly. Require
non-empty style spans in the coloured reference. Use focused `insta` snapshots
for translated plain and styled variants, keeping escape sequences, whitespace
and reasons visible. Review changes individually.

## Interfaces and dependencies

During M2 publish a compatibility table in
[the users' guide](../users-guide.md) and maintained translations. Cover both
error helpers, the closure, `LocalizedParse` and `parse_localized_command`,
including exact return types, command availability, retained fields, fallback,
migration examples and remaining limitations. Verify examples with doctests.
Leave deprecation to a separate verified release decision.

Update §6.4 and the relevant component in [design](../design.md) for ownership,
representation and any proof-driven constraints. Link any ADR under the
[style guide](../documentation-style-guide.md). Record test conventions in
[the developers' guide](../developers-guide.md). Before extracting a helper,
survey existing code and approved crates. Document its owner, allowed callers
and composition rules. Prefer a private operation shared by the two exits.
Reuse workspace dependencies, adding authorized test crates only as needed with
compatible caret ranges.

Follow the [injection guide][injection] for test isolation. Use the
[fixture guide][fixtures] and [doctest guide][doctests] for test design. Check
[CLI behaviour][cli], [documentation generation][generation] and
[dispatch][dispatch] for consumer boundaries. Apply the
[refactoring guide](../complexity-antipatterns-and-refactoring-strategies.md)
when separating fixtures from policy.

## Concrete steps and milestone acceptance

Run from the repository root in Bash. Keep builds in this worktree's `target/`.
Before M1 verify `make check-build-tools`. Use the scratch skill to create an
expiring evidence directory in the main checkout's sidecar. Set `EVIDENCE` to
that directory and `STAGE` to a unique run label. Capture focused commands the
same way as the gates. Record the base, candidate, host, flags, test totals,
failure reason and actual exit code for each run.

```bash
set -euo pipefail
for gate in check-fmt lint test markdownlint nixie; do
    make "$gate" 2>&1 | tee "${EVIDENCE:?}/${STAGE:?}-$gate.log" || {
        codes=("${PIPESTATUS[@]}")
        printf 'make=%s tee=%s\n' "${codes[@]}" >&2
        exit 1
    }
done
git diff --check
```

For expected red tests retain both statuses and inspect the assertion before
continuing. After documentation changes run `make fmt` and inspect its diff
before these checks. At both milestones require all gates to exit zero.
Formatting checks Rust and pinned Markdown formatting. Lint covers rustdoc,
Clippy, Whitaker and Python docstring coverage. Test prepares nested builds and
boundary fixtures, fetches locked dependencies, runs all targets and features
without fail-fast, then Python tests. Doctests run separately. Markdown lint
includes spelling. Nixie checks diagrams.

M1 ends with the comparative evidence and a demonstrated supported route or a
documented stop. M2 ends with passing focused suites, reviewed snapshots,
verified compatibility guidance and the same gates. Collect native Unix and
Windows results on matching hosts or CI separately. A skipped host case remains
outstanding. No manual proof or owner-only command is required. Only the owner
can approve execution, exceptions or an API change.

Review the diff at each boundary against C1 and record discrepancies here. Push
each gated commit. Use the repository checkpoint marker only for intermediate
commits. Run full gates before each milestone push. Mark 11.2.2 complete only
after all accepted evidence is present and outstanding design conflicts are
resolved.

## Tolerances (exception triggers)

Against the approved starting commit, stage intended changes and run
`git diff --cached --numstat "$BASE" -- . ':(exclude)docs/execplans/**'` with
`BASE` set to that commit. Count additions plus deletions once per file.
Exclude all ExecPlans. Proposed independent planning estimates include
contingency for one additional fixture, dependency resolution and translated
guidance respectively.

- Code, including tests, snapshots and executable recipes, has 900 lines
  plus 300 for the driver and edge fixtures.
- Configuration, including manifests and the generated lockfile, has 100
  lines plus 200 for test dependencies.
- Documentation, including guides, translations and design, has 250 lines
  plus 150 for compatibility examples.

Confirm these estimates after the initial survey. Stop before exceeding any
total, changing runtime dependencies or altering a public signature. Keep each
code file within 400 lines. Set status to BLOCKED, record alternatives, costs
and affected requirements here and wait for explicit approval.

## Risks

A formatter can change the concrete error type. A raw message can flatten
styles or duplicate an error prefix. A catalogue fallback can hide a missing
override. M1 tests type compatibility, rendering and the origin of the selected
marker before integration. Treat a missing witness as a fixture failure. Never
weaken an assertion to match the adapter.

## Idempotence and recovery

Repeat focused tests from fresh fixtures. Preserve failed logs and seeds under
new run labels. If a probe fails, keep the last working implementation and
discard only disposable prototype changes after recording the result. For a
published regression revert the affected commit through a reviewed follow-up,
rerun the gates and reopen the relevant decision. Never rewrite shared history.
No persistent data migration is involved.

## Progress

- [x] 2026-12-31 UTC. Verified the base, prerequisite, adapter and matrix.
- [x] 2026-12-31 UTC. Applied Wyvern planning and expert review findings.
- [ ] Obtain explicit approval for this draft.
- [ ] M1. Demonstrate a supported route and record the decision.
- [ ] M2. Certify public callers, guidance and native process behaviour.

## Surprises & discoveries

The current matrix test expects three display-only entries. The design
describes two. The previously suggested custom context slot cannot replace the
main message. The existing conversion branch already invokes the helper.

## Decision log

On 2026-12-31 the review separated decisions from lookups and required positive
baseline witnesses, repeated rendering and a typed cause. These checks expose a
superficially correct string that loses its source or translates again. No
replacement API has been selected.

## Artefacts and notes

Use `execplans`, `rust-router`, `rust-verification`, `kani` and `verus` for
planning and verification selection. The `codegraph-mcp` skill was unavailable.
The installed CodeGraph MCP server supplied repository queries directly. Use
`firecrawl-mcp` for upstream source gaps. Keep transient logs outside the
repository and link reviewed evidence from the implementation PR.

## Outcomes & retrospective

Planning only. No capability experiment, implementation or formal proof has
run. Record actual limitations and any remaining downstream work here after
each milestone.

## Revision note

The initial draft separates the capability decision from implementation and
reserves the matrix correction for its own roadmap task.
