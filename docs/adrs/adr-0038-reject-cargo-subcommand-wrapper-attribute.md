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

| Tool              | Pinned revision                          | Baseline lines | Repeated names |
| ----------------- | ---------------------------------------- | -------------- | -------------- |
| `cargo-orthohelp` | this repository, `origin/main`           | 17             | 3              |
| `cargo-bdd`       | `leynos/rstest-bdd` `7eebd8dcec8a48432b` | 21             | 5              |
| `cargo-theorem`   | `leynos/theoremc` `2fed20d96bcda7152daf` | 28             | 6              |

*Table 1: Baseline wrapper lines per consumer, counted as non-blank,
non-comment lines that exist only for the Cargo entry shape.*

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
| A         | Fails         | Fails     | Fails       | Fails       | Passes      |
| B         | Fails         | Fails     | Passes      | Passes      | Passes      |
| C         | Passes        | Fails     | Passes      | Passes      | Passes      |
| D         | —             | —         | —           | —           | Fails       |
| E         | Fails         | Fails     | Fails       | Fails       | Passes      |
| F         | Passes        | N/A       | Passes      | Passes      | Passes      |

*Table 2: Candidate scores against the five rubric gates.*

The failures have specific causes rather than a general verdict.

- **G1 fails for A, B and E.** The generated parser wraps the *options* type,
  and none of the three consumers' wrapped types derives `OrthoConfig`. Each
  keeps `OrthoConfig` on leaf argument types merged per selected subcommand, so
  the attribute would have no host on the type it needs to annotate. Only
  `cargo-theorem`'s wrapper enum `CargoCommand` already carries the namespace,
  which is one consumer, not two.
- **G1 fails for B separately** because its expansion calls
  `<Args as clap::CommandFactory>::command()`, and `clap::Args` does not
  implement `CommandFactory`. Every consumer's options type derives
  `clap::Args` alone, so B needs an extra derive on the options type — a host
  change, not a wrapper removal.
- **G2 fails for A, B and E.** The saving is below 9 net lines in at least two
  consumers. Repeated name strings do not make up the difference: they are a
  secondary metric that can explain a result but cannot pass the gate.
- **G3 fails for A and E.** v1 cannot be reproduced for both spellings, and
  reproducing v2 (`version` on both levels) and v7 (`subcommand_required`)
  costs two knobs, which is the limit before the macro starts re-implementing
  clap's attribute surface.
- **G4 fails for A and E** because the generated `bin_name` renders a usage
  line the consumer does not publish today. Option B passes G4 because it
  reuses the existing helper verbatim.
- **G5 fails only for D**, by construction.
- **C passes G1, G3, G4 and G5** but fails G2: its saving is real but belongs
  to one tool, so it fails the "multiple tools" test however large the saving
  is.
- **F meets D18's adoption rule on the three named fences.** D18 named the
  fences `readme-cargo-derive-subcommand`, `guide-cargo-derive-subcommand` and
  `guide-cargo-derive-merge`, not the three consumer tools; the prototype
  carried no template table, so the rows were measured directly against clap
  4.6 at EP-M5. The fences lose 9, 9 and 8 non-blank lines (threshold 3), every
  parse, help and version row is `Same` including byte-equal usage and error
  kinds, the merge pattern works through `Cli::command().get_matches()` and
  `subcommand_matches("demo")`, and `name = "cargo"` plus the `Demo` variant
  keep the injected token visible (G4). F is therefore adopted and the
  templates, design §4.17 and ADR-0004 are updated.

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
