# Architectural decision record (ADR) 0038: Reject a Cargo subcommand wrapper attribute

## Status

Accepted. No derive attribute generates the Cargo external-subcommand wrapper.
The helper and the documented templates remain the only supported routes, and
struct-level `cargo_subcommand` and `cargo_bin` are now a targeted compile
error. Option F revises the documented template to clap's single-enum form.

## Date

2026-12-16, accepted 2026-12-17.

## Context and problem statement

Cargo runs `cargo <name> [OPTIONS]` by resolving `cargo-<name>` on `PATH` and
executing it with the subcommand name injected as the second argument. A `clap`
parser that models only `cargo-<name> [OPTIONS]` rejects that token before any
application code runs. This is the *Cargo dispatch contract*.

OrthoConfig supports the contract two ways:

- [`ortho_config::cargo::external_subcommand`](../../ortho_config/src/cargo/mod.rs)
  wraps a hand-built `clap::Command` in a synthetic `cargo` parent (roadmap
  8.3.1).
- The user's guide publishes a derive template: a `#[derive(clap::Parser)]`
  enum with `#[command(name = "cargo", bin_name = "cargo-<name>")]` whose
  single variant wraps the options struct (roadmap 8.3.2, revised to clap's
  single-enum form by option F).

Design §4.17 also floated a third option that has never been built: a derive
attribute that would make the macro write the wrapper.

```rust
#[ortho_config(cargo_subcommand = "orthohelp", cargo_bin = "cargo-orthohelp")]
```

The question is whether that attribute should exist. Roadmap 8.3.3 sets the
rejection rule: reject it "unless it removes real repeated boilerplate across
multiple OrthoConfig-powered Cargo tools without hiding the Cargo dispatch
contract", and record the outcome in the design.

## Decision drivers

- The roadmap's "multiple tools" test, which templates cannot satisfy by
  construction because templates repeat deliberately.
- The Cargo dispatch contract must stay visible in the adopting source, so a
  reader can tell that `argv[1]` is Cargo's injected token without reading
  macro output.
- ADR-0004 places dispatch at the command boundary, outside `OrthoConfig::load`
  and the merge pipeline; no candidate may move it.
- A generated expansion must not silently produce a spelling that differs from
  the one a consumer already publishes, because rendered usage is part of the
  documented interface.
- The macro crate already emits a hidden `__<Name>Cli` parser, so a second
  generated parser would sit beside it.

## Options considered

### Option A: an `#[ortho_config]` attribute that generates a parser type

Generates a public `<Name>Cargo` enum deriving `clap::Parser`, whose single
variant wraps the options struct, plus an `into_parts` that keeps the inner
`ArgMatches`.

### Option B: an `#[ortho_config]` attribute that generates helper functions

Generates `<Name>::cargo_command()` and `<Name>::cargo_matches()` on the
existing options type, leaving the caller's wrapper in place.

### Option C: metadata only

An attribute that generates no parser, but the `DocMetadata` a Cargo entry
needs. Its motivating case is `cargo-theorem`'s hand-built patch.

### Option D: accept the token inside `OrthoConfig::load`

Would let the generated `load()` swallow the injected token. Scored on paper
only, because it moves dispatch into the merge pipeline and contradicts
ADR-0004.

### Option E: a library `macro_rules!` or proc-macro entry macro

Outside the `#[ortho_config]` namespace: `cargo_entry!(wrapper: Args; …)`. Same
expansion as option A, different declaration site.

### Option F: revise the documented template to clap's single-enum form

Not a macro at all. clap's cookbook writes the whole wrapper as one
`#[derive(Parser)]` enum. If the templates can shrink for free, the boilerplate
the attribute would remove is smaller than it looks. Adopted; see below.

### Option G: keep the helper and the templates unchanged

Treat the existing two routes as the supported abstraction and reject the
attribute.

## Decision outcome

**Rejected.** No macro candidate passed every rubric gate, so the helper and
the documented templates remain the supported abstraction, and the two floated
keys become a targeted compile error. Options A, B, D and E are rejected; C is
deferred; F is adopted under D18's rule, which holds on the three documented
derive fences.

The rubric was fixed before the prototype ran (ExecPlan decisions D2 and D11):

- **G1, legal host.** A candidate needs a type the consumer already writes, in
  the `#[ortho_config]` namespace, that can host the keys without adding
  configuration behaviour the tool does not want. At least two of three
  consumers must qualify.
- **G2, net saving.** At least half the smallest measured baseline, rounded up,
  in at least two consumers.
- **G3, variance coverage.** Every expansion-changing variance point is either
  reproduced or a named knob, and no candidate may need more than two knobs.
- **G4, visible contract.** The adopting source still shows that `argv[1]` is
  Cargo's token, and rendered usage is byte-identical to the baseline's.
- **G5, ADR-0004 conformance.** The expansion touches neither
  `OrthoConfig::load` nor the merge pipeline.

### Evidence: estate census

The census covers every Cargo tool owned by `leynos` that depends on
`ortho_config`, pinned to printed commits.

| Tool              | Pinned revision                                                | Baseline lines | Repeated names |
| ----------------- | -------------------------------------------------------------- | -------------- | -------------- |
| `cargo-orthohelp` | `4cc66bc8712ba962f9d9596a65772745e28c314d` (this repository)   | 17             | 3              |
| `cargo-bdd`       | `leynos/rstest-bdd` `7eebd8dcec8a48432b41ac953e3d15e9fa0bc1a8` | 21             | 5              |
| `cargo-theorem`   | `leynos/theoremc` `2fed20d96bcda7152daf9e5c6fc752e6739fbaa2`   | 28             | 6              |

*Table 1: Baseline wrapper lines per consumer, counted as non-blank,
non-comment lines that exist only for the Cargo entry shape.*

The census and the pins were produced with:

```bash
gh search code 'ortho_config' --owner leynos --filename Cargo.toml \
  --json repository,path --limit 60
git rev-parse origin/main
BDD_REF=$(gh api repos/leynos/rstest-bdd/commits/HEAD --jq .sha)
THEOREM_REF=$(gh api repos/leynos/theoremc/commits/HEAD --jq .sha)
gh api "repos/leynos/rstest-bdd/contents/crates/cargo-bdd/src/cli/invocation.rs?ref=$BDD_REF" \
  --jq .content | base64 -d | nl -ba
gh api "repos/leynos/theoremc/contents/crates/cargo-theorem/src/cli.rs?ref=$THEOREM_REF" \
  --jq .content | base64 -d | nl -ba
git show 4cc66bc8712ba962f9d9596a65772745e28c314d:cargo-orthohelp/src/cli/mod.rs | nl -ba
```

The permalinked excerpts are:

- `cargo-orthohelp`: [`cli/mod.rs`
  L54-70](https://github.com/leynos/ortho-config/blob/4cc66bc8712ba962f9d9596a65772745e28c314d/cargo-orthohelp/src/cli/mod.rs#L54-L70)
  declares `struct Cli` and `enum CargoSubcommand`;
  [`main.rs` L80](https://github.com/leynos/ortho-config/blob/4cc66bc8712ba962f9d9596a65772745e28c314d/cargo-orthohelp/src/main.rs#L80)
  extracts `.subcommand_matches("orthohelp")`;
  [`main.rs` L138-140](https://github.com/leynos/ortho-config/blob/4cc66bc8712ba962f9d9596a65772745e28c314d/cargo-orthohelp/src/main.rs#L138-L140)
  destructures `CargoSubcommand::Orthohelp(args)`.
- `cargo-bdd`: [`cli/invocation.rs`
  L50-78](https://github.com/leynos/rstest-bdd/blob/7eebd8dcec8a48432b41ac953e3d15e9fa0bc1a8/crates/cargo-bdd/src/cli/invocation.rs#L50-L78)
  shows `is_cargo_dispatched`,
  `external_subcommand("cargo-bdd", "bdd", Cli::command())` and
  `.subcommand_matches("bdd")`;
  [`cli.rs` L38-45](https://github.com/leynos/rstest-bdd/blob/7eebd8dcec8a48432b41ac953e3d15e9fa0bc1a8/crates/cargo-bdd/src/cli.rs#L38-L45)
  derives `Parser` on `Cli`.
- `cargo-theorem`: [`cli.rs`
  L93-127](https://github.com/leynos/theoremc/blob/2fed20d96bcda7152daf9e5c6fc752e6739fbaa2/crates/cargo-theorem/src/cli.rs#L93-L127)
  declares `CargoEntry`, `CargoCommand` and `command_metadata()`;
  [`cli.rs` L186](https://github.com/leynos/theoremc/blob/2fed20d96bcda7152daf9e5c6fc752e6739fbaa2/crates/cargo-theorem/src/cli.rs#L186)
  destructures `CargoCommand::Theorem(cli)`.

The smallest baseline is 17 lines, so G2's threshold is 9 net lines saved in at
least two consumers.

The counts come from an independent recount that cited every counted line and
recorded each judgement call; it exceeded a first pass by more than one line
per tool, so the cheaper-looking first pass was discarded. The revision made
the bar *harder*, not easier, and the outcome did not move. The counted lines
and the counting rule are reproduced in the EP-M1 prototype's
`tables::evidence` module and in the ExecPlan.

Two tools use `bin_name = "cargo"`; the documented template uses
`bin_name = "cargo-<name>"`. That difference is variance v1, and it is why a
generated expansion cannot reproduce both spellings at once.

### Evidence: prototype scoring

The EP-M1 prototype drove each candidate over the four argv shapes that matter:
Cargo's injected form, help, version, and the flat direct form.

| Candidate | G1 legal host | G2 saving | G3 variance | G4 contract | G5 boundary |
| --------- | ------------- | --------- | ----------- | ----------- | ----------- |
| A         | Fails         | Passes    | Fails       | Fails       | Passes      |
| B         | Fails         | Fails     | Passes      | Passes      | Passes      |
| C         | Passes        | Fails     | Passes      | Passes      | Passes      |
| D         | —             | —         | —           | —           | Fails       |
| E         | Fails         | Passes    | Fails       | Fails       | Passes      |
| F         | Passes        | N/A       | Passes      | Passes      | Passes      |

*Table 2: Candidate scores against the five rubric gates.*

The failures have specific causes rather than a general verdict.

- **G1 fails for A and B.** The generated parser wraps the *options* type, and
  none of the three consumers' wrapped types derives `OrthoConfig`: each keeps
  `OrthoConfig` on leaf argument types merged per selected subcommand. The
  prototype's host types are `cargo-orthohelp`'s `Args` (`Debug`, `ClapArgs`,
  `Clone`), `cargo-bdd`'s `Cli` (`Parser`), and `cargo-theorem`'s `TheoremArgs`
  (`Debug`, `Args`). Only `cargo-bdd`'s `Cli` supplies `CommandFactory` through
  `clap::Parser`; it still lacks `OrthoConfig`, and D11 requires a candidate's
  host to derive both `OrthoConfig` and `clap::Parser`. `cargo-bdd`'s leaf
  `StepsConfig` and `SkippedConfig` do derive both `OrthoConfig` and `Parser`,
  but they are nested options for one subcommand each, not the root `Cli` the
  Cargo entry wraps; wrapping either alone cannot reproduce the
  `cargo-bdd bdd steps` tree, so neither is a legal host. So no consumer has a
  legal host. Only `cargo-theorem`'s wrapper enum `CargoCommand` already
  carries an `#[ortho_config]` namespace derive (`OrthoConfigSubcommandDocs`),
  which is one consumer, not two.
- **G1 also fails for E** because `cargo_entry!` sits outside the
  `#[ortho_config]` namespace the roadmap's test names; it needs no host type,
  but it cannot satisfy the namespace requirement.
- **G1 fails for B separately** because its expansion calls
  `<Args as clap::CommandFactory>::command()`, and `clap::Args` does not
  implement `CommandFactory`. `cargo-bdd`'s `Cli` derives `clap::Parser`, so it
  supplies `CommandFactory` and B type-checks for that one consumer; the
  prototype exercises B only there (`CANDIDATE_B` in `tables.rs`).
  `cargo-orthohelp`'s `Args` and `cargo-theorem`'s `TheoremArgs` derive
  `clap::Args` alone, so B does not resolve for them. One consumer cannot meet
  G1's two-consumer threshold, and the missing `CommandFactory` bound is a
  compile error — it makes B a host change, not a wrapper removal.
- **G2 passes for A and E and fails for B and C.** The per-consumer counts use
  E2's counting rule: non-blank, non-comment lines in the wrapper declarations,
  variant destructuring, inner-matches extraction and its "lost token" error,
  and wrapper metadata patching; the invocation and any knobs are added lines.

  | Candidate | `cargo-orthohelp` (17) | `cargo-bdd` (21) | `cargo-theorem` (28) | Consumers at ≥9 | G2     |
  | --------- | ---------------------- | ---------------- | -------------------- | --------------- | ------ |
  | A         | 11                     | 4                | 13                   | 2               | Passes |
  | B         | 0 (no host)            | 0                | 0 (no host)          | 0               | Fails  |
  | C         | 0                      | 0                | 7                    | 0               | Fails  |
  | E         | 11                     | 4                | 13                   | 2               | Passes |
  | F         | not a macro            | —                | —                    | —               | N/A    |

  *Table 3: Net wrapper lines saved per candidate and consumer. Each net is the
  baseline counted lines removed, minus the invocation, its knobs and adoption
  glue added; the derivations follow.*

  - `cargo-orthohelp`: baseline 17 is 13 declaration lines (`Cli` and
    `CargoSubcommand` in `cli/mod.rs` L54-70), one extraction line
    (`main.rs` L80) and three destructuring lines (`main.rs` L138-140). A and
    E remove the 13 declaration lines (the extraction and destructure keep
    their shape) and add an invocation line plus one `root_version` knob line
    to reproduce v2: net 11. B has no host. C has no metadata patch to
    replace.
  - `cargo-bdd`: baseline 21 is 5 dispatch-detection lines (`cli/invocation.rs`
    L50-51, L58-60), which are orthogonal v4 and remain, and 16 lines for
    `parse_cargo_dispatched` (L63-78). A and E replace those 16 lines with an
    11-line wrapper parse and `into_parts` glue plus one invocation line: net
    4. B replaces 7 lines of wrapper construction and extraction (L66-72) with
    6 lines plus one invocation line: net 0. C has no metadata patch.
  - `cargo-theorem`: baseline 28 is 11 declaration lines (`CargoEntry`,
    L93-104), 5 lines (`CargoCommand`, L107-112), the 11-line
    `command_metadata()` patch (L117-127) and one destructuring line (L186). A
    and E remove the 16 wrapper declaration lines and add three lines: the
    invocation, a `root_version` knob for v2, and a pass-through
    `OrthoConfigSubcommandDocs` derive for v3: net 13. The metadata patch and
    destructure stay. B does not type-check. C replaces the 8-line metadata
    patch body with one generic call: net 7 (removed 8, added 1).

  Repeated name strings do not make up any shortfall: they are a secondary
  metric that can explain a result but cannot pass the gate.
- **G3 fails for A and E.** v1 cannot be reproduced for both spellings in one
  expansion. A's prototype also omits the optional `root_version` knob, which
  is why its root-version row is `Diverges("v2")`; the strongest form of either
  candidate takes that knob (counted in Table 3). Reproducing the remaining
  variance points (v7 `subcommand_required` and v3's wrapper derive) would
  exceed the two-knob limit before the macro starts re-implementing clap's
  attribute surface.
- **G4 fails for A and E** because the generated `bin_name` renders a usage
  line the consumer does not publish today. Option B passes G4 because it
  reuses the existing helper verbatim.
- **G5 fails only for D**, by construction.
- **C passes G1, G3, G4 and G5** but fails G2: its metadata attribute can sit
  on the existing `#[ortho_config]` types in `cargo-bdd` and `cargo-theorem`,
  so legal hosts exist in two consumers, but only `cargo-theorem` has a
  hand-built wrapper metadata patch to replace. Its 7 net lines saved in one
  consumer miss G2's threshold of 9 in at least two consumers. D9 keeps it
  deferred, not rejected.
- **F meets D18's adoption rule on the three named fences.** D18 named the
  fences `readme-cargo-derive-subcommand`, `guide-cargo-derive-subcommand` and
  `guide-cargo-derive-merge`, not the three consumer tools; the prototype
  carried no template table, so the rows were measured directly against clap
  4.6 at EP-M5. The fences lose 9, 9 and 9 non-blank lines (threshold 3), every
  parse, help and version row is `Same` including byte-equal usage and error
  kinds, the merge pattern works through `Cli::command().get_matches()` and
  `subcommand_matches("demo")`, and `name = "cargo"` plus the `Demo` variant
  keep the injected token visible (G4). F is therefore adopted and the
  templates, design §4.17 and ADR-0004 are updated. The probe's inputs and
  outputs are recorded below.

### Evidence: option F template parity probe

The deleted prototype carried no template table, so option F's parity was
measured directly against clap 4.6 on 2026-12-18 in a scratch, uncommitted test
on the pre-diagnostic base `f17860870` (the delivery branch's worktree target
was used). It compared `CliF`, the single-enum template — an enum
`#[command(name = "cargo", bin_name = "cargo-demo")]` whose one variant
`Demo(DemoArgs)` wraps the options — with `CliS`, the
struct-plus-`#[command(subcommand)]` template, over twelve argv rows:
`--version`, `demo --version`, `help`, `help demo`, `--help`, `demo --help`,
`demo --verbose`, `demo`, bare `cargo-demo`, `other`, `--verbose`, and
`demo --bogus`. For every row the full rendered `clap::Error` display or `ok`
was equal. Representative rows: `["cargo-demo", "demo", "--verbose"]` and
`["cargo-demo", "demo"]` parse; `["cargo-demo", "--version"]` fails as
`UnknownArgument` with `Usage: cargo-demo <COMMAND>`; `["cargo-demo", "help"]`
and `["cargo-demo", "--help"]` render the same `Usage: cargo-demo <COMMAND>`
help body; `["cargo-demo", "demo", "--help"]` renders
`Usage: cargo-demo demo [OPTIONS]`; `["cargo-demo"]` fails as
`DisplayHelpOnMissingArgumentOrSubcommand`; `["cargo-demo", "other"]` fails as
`InvalidSubcommand`.

A second probe applied `cargo-orthohelp`'s variance attributes
(`name = "cargo"`, `bin_name = "cargo"`, `version = "1.2.3"` at root and
`name = "orthohelp"`, `version = "1.2.3"` on the variant) and compared five
rows: the Cargo-injected parse of `--package d` succeeds and the inner
`subcommand_matches("orthohelp")` yields `package = Some("d")`; root
`--version` renders `cargo 1.2.3`; subcommand `--version` renders
`cargo-orthohelp 1.2.3`; root `--help` renders `Usage: cargo <COMMAND>`; and
subcommand `--help` renders `Usage: cargo orthohelp [OPTIONS]`. All five were
equal between the two templates. A supplementary scratch probe
(`template_f_value_probe.rs`) then compared the **parsed values** of the
successful rows, not just `ok`: both demo rows yield equal `DemoArgs` values
(`verbose: true` for `--verbose`, `false` without it), the `package = "d"` row
yields equal `Opts { package: Some("d") }`, each `from_arg_matches` equals
`try_parse_from`, the `verbose` flag and `package` argument match the typed
values, and root help and usage render byte-identically; it passed both tests.
The merge pattern (`CliF::command().get_matches_from`,
`CliF::from_arg_matches`, destructuring `CliF::Demo`, and
`subcommand_matches("demo").get_flag("verbose")`) also passed. The complete row
tables, parsed-value assertions and command are recorded in ExecPlan 8.3.3 under
`Artefacts and notes`.

### Evidence and verification

- **Statements about clap.** Derive behaviour for `name`, `bin_name`,
  `version`, `subcommand_required`, single-variant enums, error kinds and error
  context are clap 4.6 axioms, observed rather than proved. The prototype
  asserts them against the real parser.
- **Statements about Cargo.** The injected-token contract is a Cargo axiom,
  taken from the Cargo book's "External tools" chapter.
- **No Verus or Kani obligation.** The strongest invariant a macro would need
  is argv equivalence for every argv tail, whose truth rests on clap's parser.
  A proof would have to assume the behaviour it claims to establish, so a
  property test against the real clap is the proportionate evidence, as in
  8.3.1. There is no `unsafe` code, no arithmetic and no bounded state machine.
- **Property testing.** The helper's existing
  `wrapper_preserves_generated_leaf_command_matches` remains the argv
  equivalence evidence for the supported abstraction.

### Consequences

- The helper and the documented templates stay the only supported routes; the
  templates now use clap's single-enum form.
- Struct-level `cargo_subcommand` and `cargo_bin` become a targeted compile
  error on `OrthoConfig` and `RequiredConfigSchema`, because design §4.17
  publicized the syntax and it previously compiled and did nothing. Every other
  unknown struct-level key stays silently discarded, so forward compatibility
  is unchanged.
- The error is a source-level breaking change for a crate that already wrote
  the syntax. A search on 2026-11-28 found no attribute-form use in the estate,
  and the crates are pre-1.0, so no compatibility shim is warranted.
- Option F is adopted: the three documented derive fences now use clap's
  single-enum form, and design §4.17 and ADR-0004 record the spelling. Rendered
  usage strings are unchanged, so no migration-guide entry is needed.
- A generic `entry_doc_metadata` function is *deferred*, not rejected. It has
  one consumer today, so it fails the same multiple-tools test; roadmap item
  8.3.5 records the start condition.

## Known risks and limitations

- **The diagnostic is source-breaking.** It reaches only crates that used keys
  that never did anything, which is why it is targeted rather than a general
  unknown-key rejection.
- **The `.stderr` fixture needs maintenance** when the pinned nightly moves.
  The unit and property tests pin the message text, so the fixture is a
  secondary check.
- **The census is bounded by its search.** Only repositories owned by `leynos`
  were searched. The revisit trigger is two or more consumers that have a legal
  host, or a second consumer of documentation metadata. Either would warrant
  superseding this ADR rather than amending it.

## References

- [Roadmap item 8.3.3](../roadmap.md).
- [Design §4.17](../design.md#417-cargo-external-subcommand-entry-points).
- [ADR-0004: Cargo external-subcommand entry point](adr-0004-cargo-external-subcommand-entry-point.md).
- [ExecPlan 8.3.3](../execplans/8-3-3-evaluate-cargo-subcommand-wrappers-macro-attribute.md).
- [Cargo book: External tools](https://doc.rust-lang.org/cargo/reference/external-tools.html).
