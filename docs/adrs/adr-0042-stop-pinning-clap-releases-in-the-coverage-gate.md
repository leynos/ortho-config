# Architectural decision record (ADR) 0042: Stop pinning clap releases in the coverage gate

## Status

Accepted on 2027-01-01. The coverage gate no longer pins the versions or
checksums of `clap`, `clap_builder`, or `anstyle`. Amends
[ADR-0033](adr-0033-pre-publication-clap-coverage-gate.md).

## Date

2027-01-01.

## Context and problem statement

ADR-0033 made the gate hold `clap`, `clap_builder`, and `anstyle` to exact
reviewed versions and checksums. Every routine update of any of the three then
failed the gate, including updates that added no `ErrorKind` variant, which is
the change the gate exists to detect.

## Decision

- Drop the exact version and checksum requirements for the three crates.
- Keep the registry source requirement, the agreement between `Cargo.lock` and
  `cargo metadata`, and the single `clap` to `clap_builder` edge.
- Keep counting the `ErrorKind` variants in whichever `clap_builder` is in use
  against the reviewed total.
- Keep refusing `anstyle` if any name in the sources of the release in use is
  `ErrorKind`.

## Consequences

An update that leaves the variant count unchanged usually needs no edit to the
gate, but the count alone does not guarantee it: a source shape the gate
refuses, such as a new compiler attribute, still fails it until the gate is
extended. The accepted `pub use anstyle::*;` glob now rests on the crate's
name, its registry source, and the walk over its sources, not on a reviewed
artefact. That walk is not a proof about arbitrary dependency sources, so a new
`anstyle` release is trusted without a maintainer reading it.
