# Repository layout

This document explains the shape of the OrthoConfig repository for contributors
who need to find source code, tests, fixtures, generated artefacts, plans, and
long-lived references quickly.

The tree below is intentionally compact. It shows the authoritative top-level
layout and the critical subdirectories new contributors usually need first.

```plaintext
.
├── .cargo/
├── .github/
│   └── workflows/
├── cargo-orthohelp/
│   ├── src/
│   └── tests/
├── docs/
│   ├── adrs/
│   ├── archive/
│   ├── execplans/
│   └── rfcs/
├── examples/
│   └── hello_world/
├── ortho_config/
│   ├── src/
│   └── tests/
├── ortho_config_macros/
│   └── src/
├── ortho_l10n/
│   ├── locales/
│   └── src/
├── scripts/
│   └── tests/
├── target/
├── test_helpers/
│   └── src/
├── tests/
│   ├── fixtures/
│   └── workflow_contracts/
├── tools/
│   ├── kani/
│   ├── mold/
│   └── verus/
└── verus/
```

Diagram 1: compact repository tree.

## Top-level paths

Table 1 describes the repository paths that define the workspace shape.

| Path                        | Responsibility and conventions                                                                                                                                                                                                                                                                                                                                                                               |
| --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `.cargo/`                   | Cargo configuration carrying the dev-fast standard: the parallel `rustc` frontend everywhere (Cranelift is a disabled opt-in), plus the `mold` linker on Linux. The Makefile restates it where a recipe assigns `RUSTFLAGS`; see the developers' guide.                                                                                                                                                      |
| `.github/`                  | GitHub automation. Workflow definitions live under `.github/workflows/`, keep workflow changes small and validate YAML when possible.                                                                                                                                                                                                                                                                        |
| `.verus/`                   | Local Verus installation produced by `make install-verus`, including the solver bundled with the pinned release. Generated and ignored by Git; never edit or commit it.                                                                                                                                                                                                                                      |
| `cargo-orthohelp/`          | Workspace binary crate for generating localized documentation artefacts from `OrthoConfigDocs` metadata. Source code lives in `cargo-orthohelp/src/`; integration and golden tests live in `cargo-orthohelp/tests/`.                                                                                                                                                                                         |
| `docs/`                     | Long-lived project documentation. Use `docs/contents.md` as the index, `docs/users-guide.md` as the user's guide, `docs/developers-guide.md` as the developer's guide, `docs/design.md` and focused design documents for architecture, and `docs/roadmap.md` for active delivery planning.                                                                                                                   |
| `docs/archive/`             | Historical documentation that should remain available but is no longer the active source for future work. The archived v0.8.0 roadmap lives here.                                                                                                                                                                                                                                                            |
| `docs/execplans/`           | Living and historical execution plans for substantial tasks. Update an active ExecPlan as work proceeds so progress, decisions, and validation survive context loss.                                                                                                                                                                                                                                         |
| `examples/hello_world/`     | Example application crate used to demonstrate layered configuration, subcommands, localization, generated docs metadata, and behavioural coverage.                                                                                                                                                                                                                                                           |
| `ortho_config/`             | Core runtime crate. This is where public configuration loading, merge logic, discovery, error types, documentation IR types, localization support, and user-facing APIs live.                                                                                                                                                                                                                                |
| `ortho_config/src/`         | Runtime source modules for configuration discovery, file parsing, merge behaviour, docs metadata, error handling, localization adapters, and supporting utilities. Every module should start with a module-level `//!` comment.                                                                                                                                                                              |
| `ortho_config/tests/`       | Core crate integration and behavioural tests. Use shared helpers rather than direct environment mutation.                                                                                                                                                                                                                                                                                                    |
| `ortho_config_macros/`      | Procedural macro crate for deriving OrthoConfig-related implementations. Macro parsing, build, and generation code lives under `ortho_config_macros/src/`.                                                                                                                                                                                                                                                   |
| `ortho_l10n/`               | Reusable localization runtime crate. Owns Fluent catalogue lookup, formatting reports, embedded default resources, and the shared message identifier convention. It must not depend on configuration or Clap.                                                                                                                                                                                                |
| `ortho_l10n/locales/`       | Embedded Fluent resources used by localization support. Keep locale identifiers and message identifiers aligned with generated clap and documentation metadata.                                                                                                                                                                                                                                              |
| `scripts/`                  | Python and shell maintenance scripts for version bumping, release archives, and build-tool provisioning. The build-tool scripts support `make install-build-tools` and `make check-build-tools`; focused script tests live under `scripts/tests/`.                                                                                                                                                           |
| `target/`                   | Cargo build output, generated documentation, trybuild artefacts, and temporary build products. Do not edit or commit files from this directory.                                                                                                                                                                                                                                                              |
| `test_helpers/`             | Shared test helper crate. Put cross-crate fixtures, environment guards, and reusable assertions here rather than duplicating test infrastructure.                                                                                                                                                                                                                                                            |
| `tests/fixtures/`           | Workspace-level fixture crates and data used by integration, documentation, and generator tests. Fixtures should be minimal but representative. `windows_complexity_probe/` is the one deliberate exception to membership: its over-limit example must fail the cognitive-complexity gate, so a workspace build with `--all-features` would fail every time. `make check-windows-complexity-gate` drives it. |
| `tests/workflow_contracts/` | Workflow and Make-routing contract tests, run by `make test-workflow-contracts`. They hold the CI workflows and the build standard's Make routing to their contracts, with narrow readers for Make output and workflow shell goals.                                                                                                                                                                          |
| `tools/`                    | Repository-owned tool pins. `tools/kani/VERSION` and `tools/verus/VERSION` name the verifier releases, and `tools/verus/SHA256SUMS` pins the Verus archive. Change them only with the matching integration evidence.                                                                                                                                                                                         |
| `tools/mold/`               | The pinned `mold` linker release: `VERSION` names it and `SHA256SUMS` carries the digests that `make install-build-tools` verifies.                                                                                                                                                                                                                                                                          |
| `verus/`                    | Production Verus proofs. `VERUS_PROOF_FILES` in the `Makefile` registers the entry points a bare `make verus` verifies; a module that is not included from a registered file is not checked. Add an entry only with the inventory record the developers' guide requires.                                                                                                                                     |

## Integration test inventory

`ortho_config` carries plain `rstest` integration suites as distinct Cargo
targets. Each directory-style suite needs its own `[[test]]` stanza in
`ortho_config/Cargo.toml`; a suite without one is not compiled or run by Cargo:

- `ortho_config/tests/subcommand/mod.rs` (target `subcommand`) contains tests
  for subcommand configuration helpers in the `basic`, `cli`, `merge`,
  `nesting`, and `prefix` modules, plus the `fixtures` module that holds their
  shared `isolated_root` fixture. It shares `../support/to_anyhow.rs` through a
  `#[path]` include.
- `ortho_config/tests/clap_integration/mod.rs` (target `clap_integration`)
  contains CLI parsing tests across configuration sources in the `common`,
  `config_path`, `error_cases`, `option_cases`, and `parsing` modules, plus
  `xdg` on Unix and Redox.
- `ortho_config/tests/clap_error_coverage.rs` (target `clap_error_coverage`) is
  the pre-publication gate described in the
  [developers' guide](developers-guide.md#the-pre-publication-clap-coverage-gate).
  It reads the root `Cargo.lock` and `cargo metadata --locked --offline`,
  locates the resolved `clap_builder` source, counts `ErrorKind` variants, and
  compares them with the reviewed total. Its decisions live in
  `tests/support/clap_publication/`, its reviewed data in
  `tests/support/clap_reviewed.rs`, and its lock and source fixtures in
  `tests/fixtures/clap_publication/`.
- `ortho_config/tests/clap_error_matrix.rs` (target `clap_error_matrix`) is the
  hand-enumerated inventory of the public clap-error matrix, independent of
  `CLAP_ERROR_IDS`. It holds the compile-time length assertion and the
  invariants the committed drift tables in `tests/fixtures/clap_matrix/` are
  run against.
- `ortho_config/tests/clap_error_translations.rs` (target
  `clap_error_translations`) proves the rendering half of that matrix: every
  `Translated` identifier carries an embedded en-US message rather than relying
  on fallback text, each message renders without Fluent errors for the arguments
  `clap` supplies, an override catalogue takes precedence, and the stock
  diagnostic survives when no translation is available.
- `ortho_config/tests/clap_error_cli.rs` (target `clap_error_cli`) drives the
  `clap-error-fixture` binary as a subprocess. Its one-time fixture build is
  serialized across nextest's processes by the advisory lock in
  `tests/support/clap_error_fixture_lock.rs`.

Run any target independently with
`cargo test -p ortho_config --test subcommand`,
`cargo test -p ortho_config --test clap_integration`,
`cargo test -p ortho_config --test clap_error_coverage`,
`cargo test -p ortho_config --test clap_error_matrix`,
`cargo test -p ortho_config --test clap_error_translations`, or
`cargo test -p ortho_config --test clap_error_cli`.

## Behavioural test inventory

Behavioural suites use crate-local integration targets. The `ortho_config` and
`cargo-orthohelp` targets have top-level `tests/rstest_bdd.rs` entry points and
keep their support modules under `tests/rstest_bdd_support/`. The
`ortho_config` entry point declares the shared `tests/fixtures/` module using a
conventional `mod` declaration. Feature files are kept alongside the targets
that consume them:

- `ortho_config/tests/rstest_bdd.rs`,
  `ortho_config/tests/rstest_bdd_support/`, and `ortho_config/tests/features/`
- `cargo-orthohelp/tests/rstest_bdd.rs`,
  `cargo-orthohelp/tests/rstest_bdd_support/`, and
  `cargo-orthohelp/tests/features/`
- `examples/hello_world/tests/rstest_bdd/` and
  `examples/hello_world/tests/features/`

The `cargo-orthohelp` PowerShell golden tests keep their fixture at
`cargo-orthohelp/tests/golden/powershell_fixture.rs`, beside the target that
uses it.

## Shared test-support modules

These modules provide shared integration-test infrastructure:

- `ortho_config/tests/support/to_anyhow.rs` owns the `ToAnyhow` trait. It
  converts `OrthoResult<T>` to `anyhow::Result<T>`, preserving the original
  error as the `anyhow` source. Integration targets that report failures with
  `anyhow` should use this single conversion point.
- `ortho_config/tests/support/discovery_builder.rs` owns the `discovery_with`
  builder. It creates an independent `ConfigDiscovery` over the caller's
  `MapEnv`, with no other environment or filesystem access, for deterministic
  injected-source discovery tests.
- `ortho_config/tests/rstest_bdd_support/behaviour/steps/common.rs` owns the
  `set_scalar_once`, `set_nonblank_scalar_once`, and `SlotTakeOrExt::take_or`
  helpers, alongside `config_fixture`, `shared_sources`, and
  `isolated_home_env`. Step modules under `behaviour/steps/` use them for
  scalar-slot validation, descriptive missing-slot errors, temporary fixture
  files, shared environment source pairs, and home-directory isolation.
- `ortho_config/tests/subcommand/fixtures.rs` owns the `isolated_root` fixture
  and the `close_discovery` constructor. They pair a temporary root with a
  discovery source closed against the ambient environment, with the Unix global
  rung pinned to that root. The `subcommand` target's child modules reach them
  as `super::fixtures`; other targets keep their own setup.

## Important root files

Table 2 lists root files that carry project policy or workspace behaviour.

| Path                       | Responsibility and conventions                                                                                                                              |
| -------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `AGENTS.md`                | Repository instructions for automated coding agents and contributors working through the same workflow. Read it before making changes.                      |
| `Cargo.toml`               | Workspace manifest. Keep dependency and member changes deliberate and consistent with the dependency policy in `AGENTS.md`.                                 |
| `Cargo.lock`               | Workspace lock file. For rebase conflicts, prefer the `main` branch version first, then rebuild the lock file through Cargo.                                |
| `Makefile`                 | Canonical local task runner. Prefer Make targets over raw commands for formatting, linting, tests, documentation checks, and release validation.            |
| `.markdownlint-cli2.jsonc` | Markdown lint configuration. Documentation changes should pass `make markdownlint`.                                                                         |
| `typos.local.toml`         | Narrow repository-specific spelling policy merged with the shared estate dictionary.                                                                        |
| `typos.toml`               | Generated en-GB-oxendict spelling configuration. Regenerated by `make spellcheck` from the live shared dictionary and `typos.local.toml`; do not hand-edit. |
| `clippy.toml`              | Clippy configuration. Lint suppressions should be rare, tightly scoped, and justified.                                                                      |
| `rust-toolchain.toml`      | Dated nightly pin, moved by Dependabot; components and rationale are in the developers' guide. Do not change it incidentally.                               |
| `CHANGELOG.md`             | Release history. Update it when user-visible behaviour changes or migration notes are required.                                                             |
| `README.md`                | Repository-level introduction. Keep deep design and contributor detail in `docs/` and link to it from the README when needed.                               |

## Generated and scratch artefacts

`target/` is the normal build and generated-output location. It may contain
compiled crates, generated Rust documentation, `trybuild` crates, and temporary
documentation output. It is not a source directory.

Temporary logs and scratch files should use `/tmp`, following the command-log
patterns in `AGENTS.md`. Do not use `/tmp` as a build target, and do not create
isolated Cargo caches unless the repository instructions explicitly change.

## Documentation ownership

Long-lived documentation belongs under `docs/`. Architectural decision records
belong under `docs/adrs/`, and proposals for review belong under `docs/rfcs/`.
Both use four-digit serials and title slugs as specified in the
[documentation style guide](documentation-style-guide.md). Active plans belong
under `docs/execplans/`, while historical plans or roadmaps that should remain
readable but should not drive future work belong under `docs/archive/`.

When adding, renaming, or removing documentation, update
[Documentation contents](contents.md) in the same change.
