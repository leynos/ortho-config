.PHONY: help all clean test test-warmup test-warmup-full boundary boundary-prepare build release lint lint-clippy lint-whitaker yamllint actionlint \
	lint-whitaker-windows check-whitaker-windows-target \
	install-whitaker-windows-target check-windows-complexity-gate \
	docstring-coverage fmt check-fmt markdownlint spellcheck spelling nixie \
	typecheck msrv-build python-test-deps publish-check publish-dry-run powershell-wrapper-validate \
	test-workflow-contracts test-bump-confinement test-scripts \
	install-kani kani-check install-verus \
	verus-toolchain kani kani-full verus \
	install-build-tools check-build-tools install-markdown-tools FORCE

CRATE ?= ortho_config
CARGO ?= cargo
CARGO_HOME ?= $(HOME)/.cargo
WHITAKER ?= whitaker
PUBLISH_CHECK_CARGO_REAL ?= $(shell command -v $(CARGO))
BUILD_JOBS ?=
# The development build standard: the parallel `rustc` frontend, the default
# LLVM backend, and the `mold` linker are the defaults for development, test,
# lint and typecheck builds.
# `.cargo/config.toml` carries them, so a bare `cargo` invocation gets them
# too; this block restates them where a recipe assigns `RUSTFLAGS`.
#
# Why restate: Cargo selects a single `rustflags` source rather than merging
# them, and an assigned `RUSTFLAGS` outranks every `rustflags` table in the
# configuration. A recipe that assigned only `-D warnings` would therefore
# silently build without the standard and still report success.
# tests/workflow_contracts/build_standard_routing_test.py holds these variables
# equal to the configuration file for each host it names; change one without
# the other and that contract fails.
#
# Release and packaging builds, coverage, and the Whitaker suite are excluded
# and say so where they assign `RUSTFLAGS` below. `BUILD_STANDARD=0` turns the
# standard off for one invocation, for a toolchain that is not the pinned
# nightly (the advisory `clippy-beta` job): the parallel frontend is
# nightly-only, so a stable or beta compiler refuses it outright.
BUILD_STANDARD ?= 1
# Cargo reads `CARGO_ENCODED_RUSTFLAGS` in preference to `RUSTFLAGS`, and an
# empty value wins as well. A value inherited from an enclosing Cargo run would
# therefore displace every route below, including the release and MSRV recipes
# that assign `RUSTFLAGS` on purpose and the gates that restate the standard.
# `unexport` keeps the variable out of the recipes' environment, so the routes
# this file states are the routes that run.
#
# The one exception is the warm-up run as nextest's setup script, and it is
# defined by its shape, not by who calls it: `WARMUP_ENV` given on the command
# line and empty, and no goal but the setup-script targets: the two warm-ups
# (see `test-warmup` below) and `boundary-prepare`, which nextest runs the same
# way. There the coverage run supplies the flags, and `cargo-llvm-cov` hands
# them over as `CARGO_ENCODED_RUSTFLAGS` when they cannot be space-encoded, so
# dropping the variable would warm a different artefact from the run it warms.
# Any other goal, alone or beside the warm-up, and any non-empty `WARMUP_ENV`
# (whose assignment an inherited encoded value would override), still drops it,
# so the release and MSRV routes keep their own `RUSTFLAGS`.
# tests/workflow_contracts/build_standard_routing_test.py holds both halves.
WARMUP_ONLY_GOALS = test-warmup test-warmup-full boundary-prepare
COVERAGE_WARMUP_CALL = $(and $(filter command line,$(origin WARMUP_ENV)),$(if $(strip $(WARMUP_ENV)),,yes),$(MAKECMDGOALS),$(if $(filter-out $(WARMUP_ONLY_GOALS),$(MAKECMDGOALS)),,yes))
ifeq ($(COVERAGE_WARMUP_CALL),)
unexport CARGO_ENCODED_RUSTFLAGS
endif
STANDARD_THREADS_FLAG ?= -Zthreads=8
# Cranelift disabled estate-wide on 14 November 2026 (concordat ADR; review 14 May 2027). Uncomment to opt back in.
# STANDARD_BACKEND_FLAG ?= -Zcodegen-backend=cranelift
# STANDARD_DEV_FAST_CFG ?= --cfg=ortho_config_dev_fast --check-cfg=cfg(ortho_config_dev_fast)
STANDARD_BACKEND_FLAG ?=
STANDARD_DEV_FAST_CFG ?= --check-cfg=cfg(ortho_config_dev_fast)
STANDARD_MOLD_FLAG ?= -Clink-arg=-fuse-ld=mold
MOLD_VERSION_FILE ?= tools/mold/VERSION
MOLD_SHA256SUMS_FILE ?= tools/mold/SHA256SUMS
BUILD_TOOLS_PREFIX ?= $(HOME)/.local
# Exported rather than interpolated into the recipes. Make hands an exported
# variable to the child process directly, so a path containing a quote cannot
# break the command line the shell parses.
export MOLD_VERSION_FILE MOLD_SHA256SUMS_FILE BUILD_TOOLS_PREFIX
# `mold` ships for Linux only. macOS and Windows keep the platform linker,
# matching the `[target.*]` table in `.cargo/config.toml`. `OS` is set by
# Windows and by no other host.
ifeq ($(OS),Windows_NT)
BUILD_HOST_OS ?= Windows_NT
else
BUILD_HOST_OS ?= $(shell uname -s)
endif
STANDARD_RUSTFLAGS = $(if $(filter 1,$(BUILD_STANDARD)),\
	$(STANDARD_THREADS_FLAG) $(STANDARD_BACKEND_FLAG) $(STANDARD_DEV_FAST_CFG)\
	$(if $(filter Linux,$(BUILD_HOST_OS)), $(STANDARD_MOLD_FLAG)))
# Warnings denied, plus the standard. Every gate recipe that runs Cargo uses it.
GATE_RUSTFLAGS = RUSTFLAGS="-D warnings $(STANDARD_RUSTFLAGS)"
# A debug build keeps the caller's warning policy rather than imposing one.
DEBUG_RUSTFLAGS = RUSTFLAGS="$(STANDARD_RUSTFLAGS)"
# A strict warning policy without the development standard.
STRICT_RUSTFLAGS = -D warnings
# Release builds take none of the standard. Assigning `RUSTFLAGS` at all, even
# to the empty string, displaces the configuration file's `rustflags` tables,
# which is the whole mechanism.
RELEASE_RUSTFLAGS = RUSTFLAGS=""
# The MSRV is read from the manifest, as major.minor, so the build cannot drift
# from the promise. CI's matrix leg names the same major.minor and passes it in
# (MSRV=1.89), and a contract holds the two equal. `?=` is lazily expanded, so
# the shell only runs for the target that needs it.
MSRV ?= $(shell awk -F'"' '/^rust-version[[:space:]]*=/ { print $$2; exit }' Cargo.toml | cut -d. -f1,2)
# The build-tools install prefix leads PATH: `-fuse-ld=mold` resolves by PATH
# order, so the pinned release must outrank any distribution `mold`. Windows
# separates PATH entries with `;`, so the prefix is not prepended there.
ifneq ($(OS),Windows_NT)
export PATH := $(BUILD_TOOLS_PREFIX)/bin:$(PATH)
endif
# One lint invocation for every caller: the pinned-toolchain `build-test`
# job and the advisory `clippy-beta` job both run it through `lint-clippy`,
# so CI states its strictness once, here, rather than in two workflow steps
# that can drift apart.
CLIPPY_FLAGS ?= --workspace --all-targets --all-features -- -D warnings
MDLINT ?= markdownlint-cli2
# `make fmt` and `make check-fmt` call mdtablefix directly. `--git` selects the
# Markdown files Git tracks and `--include-untracked` adds the untracked files
# Git does not ignore, so a new document is formatted before it is staged.
# The release is pinned exactly, because `--wrap` decides where a line breaks
# and a different release rewrites documents this one leaves alone. `--check`
# and `--git` arrived in 0.6.0, which is why the pin cannot fall below it.
# `tools/mdtablefix/VERSION` holds the pin; CI's `Install mdtablefix` step
# carries the same version, and a workflow contract holds the two together.
MDTABLEFIX ?= mdtablefix
MDTABLEFIX_VERSION_FILE ?= tools/mdtablefix/VERSION
MDTABLEFIX_VERSION = $(shell cat $(MDTABLEFIX_VERSION_FILE))
MDTABLEFIX_SELECT = --git --include-untracked
MDTABLEFIX_RULES = --wrap --renumber --breaks --ellipsis --fences
# Both recipes run this before mdtablefix touches a file. `--version` prints
# the program name then the release, so the last field is the version; reading
# that field keeps the comparison working if the prefix changes. A missing
# executable leaves the field empty, which is reported as the mismatch it is.
MDTABLEFIX_GUARD = installed=$$($(MDTABLEFIX) --version 2>/dev/null | awk '{print $$NF}'); \
	if [ "$$installed" != "$(MDTABLEFIX_VERSION)" ]; then \
		printf '%s\n' \
			"mdtablefix: expected $(MDTABLEFIX_VERSION) from $(MDTABLEFIX_VERSION_FILE), found $${installed:-nothing}" \
			"mdtablefix: run 'make install-markdown-tools' to install the pinned release" >&2; \
		exit 1; \
	fi
NIXIE ?= nixie
# The CV-005 CodeScene contracts live in shared-actions and run from a full
# commit, so a fix is a pin bump. `.github/cv005.toml` holds this repository's
# only parameters.
CV005_CONTRACTS_REF ?= 56b5ee0bdce16f04c9dab3a401be5a5fdedacd11
CV005_CONTRACTS = $(UV_GATE) tool --python 3.13 --from 'git+https://github.com/leynos/shared-actions@$(CV005_CONTRACTS_REF)\#subdirectory=packages/cv005-contracts' -- cv005-contracts
# Single source of truth for the spelling gate. The builder pins the typos
# binary and owns the shared dictionary, so CI consumes it through the
# spellcheck target and the Makefile and CI cannot drift apart.
TYPOS_CONFIG_BUILDER_VERSION ?= v0.1.4
TYPOS_CONFIG_BUILDER = $(UV) tool run --python 3.14 --from \
	"git+https://github.com/leynos/typos-config-builder.git@$(TYPOS_CONFIG_BUILDER_VERSION)" \
	typos-config-builder
PUBLISH_CHECK_FLAGS ?=
PYTHON_VENV ?= scripts/.venv
# Every uv call goes through the vendored helper, which cleans the environment,
# uses the global uv cache, runs offline first and goes online at most once. See
# https://github.com/leynos/shared-actions/tree/main/uv_gate for the contract.
# Called directly: typos-config-builder at a release tag, which the spelling
# baseline requires.
UV_GATE ?= python3 scripts/uv_gate.py
UV ?= uv
# The helper finds uv on PATH, so a caller's UV=/path/to/uv is honoured by putting
# that uv's directory first on PATH for every recipe.
export PATH := $(if $(findstring /,$(UV)),$(patsubst %/,%,$(dir $(UV))):)$(PATH)
# The interpreter for the repository's own maintenance scripts, as distinct
# from `PYTHON_VERSION`, which names the interpreter `uv` downloads for the
# test suites. `python3` is what CI already runs them with.
PYTHON ?= python3
PYTHON_VERSION ?= 3.13
PYTHON_DEPS_FILE ?= scripts/requirements-test.txt
GIT ?= git
PYTEST_FLAGS ?= --doctest-modules scripts/uv_gate.py scripts/bump_version.py scripts/discard_build_trees.py \
	scripts/next_publish_version.py \
	scripts/release_archive.py scripts/release_archive_naming.py \
	scripts/verify_child_cargo_reader_equivalence.py \
	scripts/verify_release_archives.py scripts/verify_windows_complexity_gate.py \
	scripts/whitaker_channel_model.py scripts/whitaker_windows_target.py \
	scripts/windows_complexity_host.py scripts/windows_complexity_probe.py \
	scripts/windows_gate_support.py \
	scripts/tests -q
# Pinned rather than tracking the default branch: the publish step depends
# on the pre-flight skip (leynos/lading#261), and `lading bump` now validates
# every write target before it mutates anything (leynos/lading#409, merged as
# #411). This SHA is the `v0.4.0b1` tag commit and the PR #411 merge. An
# unpinned `uvx --from git+...` would change what the release helper runs
# without anyone editing this repository.
LADING_REF ?= 656506d5a8ee5bd2822c28004436c2a50e77b01c
# lading 0.4 requires CPython 3.14 or later, so the interpreter is named
# rather than left to whatever `uv` finds first on the runner.
LADING ?= $(UV_GATE) tool --python cpython@3.14 --from git+https://github.com/leynos/lading@$(LADING_REF) -- lading
POWERSHELL ?= pwsh

# The shared package has a separate Python 3.14 requirement. Keep its isolated
# interpreter and repository-local uv state out of the existing script tools.
PROVER_TOOLS_SOURCE ?= 74b3faf341f0f95199730e199d9f914e4fc1a125
PROVER_TOOLS = $(UV_GATE) tool --python 3.14 --from 'git+https://github.com/leynos/rust-prover-tools@$(PROVER_TOOLS_SOURCE)' -- prover-tools

# shell_quote produces a POSIX shell expression for one literal value. The
# package parses KANI's command string with shlex, so quote the path once for
# that parser and again for this recipe's shell.
shell_quote = '$(subst ','"'"',$(1))'
KANI ?= $(CARGO_HOME)/bin/cargo-kani
KANI_SHLEX_COMMAND = $(call shell_quote,$(KANI))
KANI_COMMAND_ARGUMENT = $(call shell_quote,$(KANI_SHLEX_COMMAND))
KANI_FLAGS ?=
KANI_INSTALL_FLAGS ?=
KANI_SMOKE_HARNESSES ?=
KANI_ALL_HARNESSES ?=
VERUS_FLAGS ?=
# Registered production proofs. `verus/profile_redaction.rs` proves
# noninterference and projection integrity for the profile-field disclosure
# boundary (roadmap 9.1.2); the model, its mapping to production, and its
# residual testing boundary are documented in the file itself.
VERUS_PROOF_FILES ?= verus/profile_redaction.rs
VERUS_INSTALL_FLAGS ?=
# A Verus release only accepts the Z3 build it shipped with: 0.2026.01.30
# expects 4.12.5 and refuses to run against a newer solver. The shared package's
# standalone `z3 install` pins 4.16.0 for other repositories, and its `verus
# run` qualifies any `VERUS_Z3_PATH` against that pin. This Makefile therefore
# sets no `VERUS_Z3_PATH`, so Verus uses the solver bundled with its release.
VERUS_VERSION := $(strip $(shell cat tools/verus/VERSION 2>/dev/null))
# Verus embeds the exact Rust toolchain it was built with and refuses to run
# without it. The release names that toolchain in its own version.json, so read
# it from there rather than duplicating a pin that could drift from the release.
VERUS_TOOLCHAIN_FILE ?= $(CURDIR)/.verus/$(VERUS_VERSION)/verus/version.json
VERUS_REQUIRED_TOOLCHAIN = $(strip $(shell sed -n \
	's/.*"toolchain": *"\([^"]*\)".*/\1/p' \
	$(call shell_quote,$(VERUS_TOOLCHAIN_FILE)) 2>/dev/null))

ifeq ($(OS),Windows_NT)
NULL_DEVICE ?= NUL
else
NULL_DEVICE ?= /dev/null
endif
UV_RUN := $(UV_GATE) tool --python $(PYTHON_VERSION) --from 'pytest==9.2.0' --with-requirements $(PYTHON_DEPS_FILE) --
PYTEST ?= $(UV_RUN) python -m pytest
# The maintenance-script tests and doctests, as `make test` and CI both run
# them. CI adds `--run-lading-integration` through SCRIPT_TEST_FLAGS.
SCRIPT_TEST_FLAGS ?=
SCRIPT_TESTS = $(PYTEST) $(PYTEST_FLAGS) -n auto $(SCRIPT_TEST_FLAGS)
RUSTDOC_FLAGS ?= -D warnings

define BUILD_LIBRARY_COMMAND
$(if $(findstring release,$(@)),$(RELEASE_RUSTFLAGS),$(DEBUG_RUSTFLAGS)) \
$(CARGO) build $(BUILD_JOBS)                            \
  $(if $(findstring release,$(@)),--release)            \
  --lib
@# Copy artefacts only when the cargo output and make target differ.
src=target/$(if $(findstring release,$(@)),release,debug)/lib$(CRATE).rlib; \
if [ "$$src" != "$@" ]; then \
  install -Dm644 "$$src" "$@"; \
fi
endef

build: target/debug/lib$(CRATE).rlib ## Build debug library
release: target/release/lib$(CRATE).rlib ## Build release library

all: check-fmt typecheck lint test markdownlint nixie

clean: ## Remove build artefacts
	$(CARGO) clean
	rm -rf $(PYTHON_VENV)

test: check-build-tools python-test-deps test-warmup boundary-prepare ## Run tests with warnings treated as errors
	$(GATE_RUSTFLAGS) $(CARGO) fetch --locked
	$(GATE_RUSTFLAGS) $(CARGO) test --all-targets --all-features --no-fail-fast $(BUILD_JOBS)
	$(SCRIPT_TESTS)

test-scripts: ## Run the maintenance-script tests and doctests
	$(SCRIPT_TESTS)

# The test binaries whose timed bodies start a nested Cargo build: trybuild
# scratch projects, generated documentation workspaces, and the cargo-orthohelp
# and example harnesses. A nested build is outside `cargo test`'s own
# dependency graph, so it pays a full dependency compile (and compile-admission
# queueing) inside the test's own deadline. `test-warmup` runs the cheapest
# binaries that fill the trybuild scratch trees once, sequentially, before the
# timed run, so a timed run whose flags and features match the warm-up's finds
# those target directories warm (see `WARMUP_ENV` and `WARMUP_FEATURES`). The
# binaries are run rather than only built because trybuild builds its scratch
# project when it runs and offers no build-only mode.
#
# Two lists, because the cost of a warm-up is repeated test time on every
# warm run. The first holds the binaries whose cold nested build is the most
# expensive and whose warm run is short; `make test` pays for those alone. The
# second holds the binaries whose test bodies are heavy (generated workspaces,
# the cargo-orthohelp scenarios) or whose cold build is a few seconds;
# nextest's setup script adds them, because nextest terminates a test at its
# own allowance. These lists cover the trybuild, documentation-workspace and
# BDD binaries, plus `golden_tests` for the cargo-orthohelp bridge: every
# bridge binary (`golden_tests`, `cli_dispatch`, `documented_command` and the
# agent-context ones) builds its generated bridge crate in the one shared
# `target/orthohelp` directory, so running the first of them fills the
# dependency compile for all (cold 49 s, then 5 s warm; the others add 1 to 16 s
# on a warm directory).
# `ortho_l10n --test boundary` has its own step, `boundary-prepare`, below.
#
# `.config/nextest.toml` runs `test-warmup-full` as its setup script, so the
# lists live in one place. A failure here fails the run with the failing
# test's own output rather than a later timeout. `--no-fail-fast` runs every
# warm-up binary first, so the failure list is complete.
NESTED_WARM_TESTS = \
	-p ortho_config --test boolean_cli_trybuild --test compile_fail \
	-p ortho_config_macros --test evidence_trybuild \
	-p ortho_config_windows_support --test compile_time \
	-p ortho_config_test_helpers --test compile_time \
	-p cargo-orthohelp --test compile_time --test golden_tests
NESTED_WARM_TESTS_HEAVY = \
	-p ortho_config \
	--test crate_path_trybuild --test declarative_merge_trybuild \
	--test documentation_examples_rust_tests --test env_source_trybuild \
	--test generated_lint_trybuild --test identifier_artefact_e2e \
	--test localization_trybuild --test localized_parse_trybuild \
	--test subcommand_trybuild \
	-p cargo-orthohelp --test rstest_bdd
# `WARMUP_ENV` is the compiler-flag assignment the warm-up builds under. It must
# match the run it warms: a nested build under other flags is a different
# artefact. By default `make test` passes the gate's flags; nextest's setup
# script clears it, because the coverage run supplies its own instrumented
# flags, and then inherits them whole (the `unexport` above is lifted for that
# case). A value inherited from the environment or given on the command line
# changes the warm-up's flags without changing the workspace run's, so do not
# set or clear it for `make test`: the warm-up would build under other flags
# from the gate it warms.
WARMUP_ENV ?= $(GATE_RUSTFLAGS)
# `WARMUP_FEATURES` is the feature selection the warm-up builds with, for the
# same reason: trybuild derives the features of its scratch build from the test
# binary, so a warm-up built with other features warms a different artefact. The
# default is the gate's. A coverage leg that selects features states them to
# the setup script through this variable (see the `env:` of its step in
# `.github/workflows/ci.yml`). Two limits follow. A local `cargo nextest run`
# with default features warms with `--all-features` unless this is set to match
# it. And make reads this variable from the environment, so a stray value there
# changes `make test`'s warm-up without changing its workspace run: unset it.
WARMUP_FEATURES ?= --all-features
.PHONY: miri-windows-support
miri-windows-support: ## Interpret portable Windows boundary tests without native linker flags
	RUSTFLAGS="" $(CARGO) miri test --locked -p ortho_config_windows_support --lib

test-warmup: ## Fill the nested Cargo target directories the timed tests start builds in
	$(WARMUP_ENV) $(CARGO) fetch --locked
	$(WARMUP_ENV) $(CARGO) test --locked $(WARMUP_FEATURES) --no-fail-fast $(NESTED_WARM_TESTS)

test-warmup-full: ## test-warmup plus the heavier nested builders (nextest's setup script)
	$(WARMUP_ENV) $(CARGO) fetch --locked
	$(WARMUP_ENV) $(CARGO) test --locked $(WARMUP_FEATURES) --no-fail-fast $(NESTED_WARM_TESTS) $(NESTED_WARM_TESTS_HEAVY)

# The boundary contracts are the evidence that an application depending on the
# localization runtime alone never resolves the configuration facade, the derive
# macros, Figment, or Clap. They build and test foreign package roots under
# `target/localization-boundary`, so they cost minutes rather than seconds and
# are worth a target of their own: a boundary failure should be identifiable
# without re-running the whole workspace.
#
# This is a focused entry point, not a second copy of the claim. `make test`
# already runs it, because `--all-targets` reaches the declared `[[test]]
# boundary` target, and CI's coverage lane reaches it through nextest's default
# filter. `--offline` matches the fixtures: resolution that silently fetched
# from crates.io would prove something about the network instead of the shared
# package cache. The fixture target is deliberately kept between runs, so a
# warm run is not evidence of a cold download.
boundary: check-build-tools boundary-prepare ## Prove the standalone runtime boundary against foreign consumer roots
	$(GATE_RUSTFLAGS) $(CARGO) test -p ortho_l10n --test boundary --offline $(BUILD_JOBS)

# The boundary contracts check a preparation record instead of packaging inside
# their own allowance. `cargo package --verify` compiles the packaged closure
# on every run, so a warm target does not shorten it, and on a shared host the
# compile-admission queue alone outlasted the allowance while the code under
# test was sound (#700, #755). This target runs the two verified `cargo package`
# invocations, then builds every consumer shape's tests without running them,
# under no per-test deadline (a three-hour hang guard stands in), and writes a
# record binding the result to the sources, the lockfile and the toolchain. The
# timed contracts refuse a missing or stale record with a message that names
# this target, so `make test` and `make boundary` depend on it, and nextest's
# `boundary-prepare` setup script runs it with `WARMUP_ENV=` for the coverage
# run's own flags. A failure here carries the failing invocation's own output.
boundary-prepare: check-build-tools ## Package and warm the boundary fixtures outside the timed contracts
	$(WARMUP_ENV) $(CARGO) test -p ortho_l10n --test boundary --offline $(BUILD_JOBS) -- --ignored prepare_boundary_fixtures

python-test-deps: ## Ensure Python test dependencies are provisioned
	$(PYTEST) --version > $(NULL_DEVICE)

# --doctest-modules so the examples in the contract helpers are executed
# rather than displayed: they document how a Makefile recipe is parsed, and
# an example that has drifted from the parser is worse than none.
#
# Upper bounds as well as lower: this target bypasses
# scripts/requirements-test.txt and has no lockfile, so an unbounded
# requirement lets a future major release change collection or doctest
# behaviour with no edit to this repository. hypothesis arrived with the
# coverage-ceiling contract (#482) and is bounded for the same reason.
test-workflow-contracts: ## Validate the workflow caller contracts, including the shared CV-005 shape
	$(CV005_CONTRACTS) check --repository .
	$(UV_GATE) tool --from 'pytest==9.0.2' --with 'pyyaml>=6,<7' --with 'hypothesis>=6,<7' --with 'pytest-xdist==3.8.0' -- pytest \
		tests/workflow_contracts \
		--doctest-modules -q -n auto --dist loadfile

# The confinement suite drives the pinned Lading revision against temporary
# workspaces. Its rejection cases assert that a `Preflight error:` leaves every
# byte of the tree unchanged, so it exercises the real CLI rather than a stub.
# It is opt-in because the first run fetches Lading through `uvx` and every case
# invokes Cargo; the ordinary `make test` lane collects it but skips it.
test-bump-confinement: ## Prove the delegated bump rejects escaping write targets
	$(PYTEST) scripts/tests/test_bump_version_confinement.py \
		--run-lading-integration -q

install-kani: ## Install the repository-pinned Kani release in CARGO_HOME
	PATH=$(call shell_quote,$(CARGO_HOME)/bin):$$PATH \
		$(PROVER_TOOLS) kani install --repo-root $(call shell_quote,$(CURDIR)) \
		$(KANI_INSTALL_FLAGS)

kani-check: ## Check the selected Kani executable against tools/kani/VERSION
	$(PROVER_TOOLS) kani check-version --repo-root \
		$(call shell_quote,$(CURDIR)) --kani-command $(KANI_COMMAND_ARGUMENT)

install-verus: ## Install the pinned Verus release and the Rust toolchain it needs
	$(PROVER_TOOLS) verus install --repo-root \
		$(call shell_quote,$(CURDIR)) $(VERUS_INSTALL_FLAGS)
	@$(MAKE) --no-print-directory verus-toolchain

# A separate target so the toolchain name is read after the install has written
# version.json, rather than when this Makefile was first parsed.
verus-toolchain: ## Ensure the Rust toolchain required by the pinned Verus is installed
	@if [ -z "$(VERUS_REQUIRED_TOOLCHAIN)" ]; then \
		printf '%s\n' \
			'VERUS-TOOLCHAIN: $(VERUS_TOOLCHAIN_FILE) does not name a toolchain' >&2; \
		exit 2; \
	fi
	rustup toolchain install $(call shell_quote,$(VERUS_REQUIRED_TOOLCHAIN)) --profile minimal

kani: ## Run the registered Kani smoke harnesses
	@if [ -z "$(strip $(KANI_SMOKE_HARNESSES))" ]; then \
		printf '%s\n' 'FORMAL-EMPTY: no production Kani harnesses registered' >&2; \
		exit 2; \
	fi
	$(MAKE) --no-print-directory kani-check
	@set -e; for harness in $(KANI_SMOKE_HARNESSES); do \
		$(call shell_quote,$(KANI)) $(KANI_FLAGS) --harness "$$harness"; \
	done

kani-full: ## Run every registered production Kani harness
	@if [ -z "$(strip $(KANI_ALL_HARNESSES))" ]; then \
		printf '%s\n' 'FORMAL-EMPTY: no production Kani harnesses registered' >&2; \
		exit 2; \
	fi
	$(MAKE) --no-print-directory kani-check
	@set -e; for harness in $(KANI_ALL_HARNESSES); do \
		$(call shell_quote,$(KANI)) $(KANI_FLAGS) --harness "$$harness"; \
	done

verus: ## Run explicitly selected production Verus proof files
	@if [ -z "$(strip $(VERUS_PROOF_FILES))" ] && \
		[ -z "$(findstring --proof-file,$(VERUS_FLAGS))" ]; then \
		printf '%s\n' 'FORMAL-EMPTY: no production Verus proofs registered' >&2; \
		exit 2; \
	fi
# Execution never installs. `--no-install-missing` stops the runner fetching
# the Verus binary, and `--no-ensure-toolchain` stops it running `rustup`; both
# are treated as separate options, so passing only the first would still let a
# proof run install a toolchain behind the caller's back. `make install-verus`
# is the single installing step.
	$(PROVER_TOOLS) verus run --repo-root $(call shell_quote,$(CURDIR)) \
		--no-install-missing --no-ensure-toolchain \
		$(foreach proof,$(VERUS_PROOF_FILES),--proof-file $(call shell_quote,$(proof))) \
		$(VERUS_FLAGS)

# will match target/debug/libmy_library.rlib and target/release/libmy_library.rlib
target/%/lib$(CRATE).rlib: FORCE ## Build library in debug or release
	$(BUILD_LIBRARY_COMMAND)

# Only the debug build uses the standard, so only it needs the standard's tools.
# A release build must not fail for want of a linker it will not use.
target/debug/lib$(CRATE).rlib: | check-build-tools

FORCE:

lint: lint-clippy lint-whitaker docstring-coverage yamllint actionlint ## Run linters with warnings denied

lint-clippy: check-build-tools ## Run rustdoc and Clippy with warnings denied
	$(GATE_RUSTFLAGS) RUSTDOCFLAGS="$(RUSTDOC_FLAGS)" $(CARGO) doc --workspace --all-features --no-deps
	$(GATE_RUSTFLAGS) $(CARGO) clippy $(CLIPPY_FLAGS)

# Whitaker runs on the toolchain its installer manages, not on this
# repository's, so it takes none of the development standard: the parallel
# frontend and `mold` would be applied to a different compiler, and `mold` is
# not a prerequisite it can rely on. The assignment deliberately uses
# STRICT_RUSTFLAGS alone, not GATE_RUSTFLAGS.
lint-whitaker: ## Run the Whitaker Dylint suite with warnings denied
	RUSTFLAGS="$(STRICT_RUSTFLAGS)" $(WHITAKER) --all -- --workspace --all-targets --all-features

# Whitaker lints inside the compiler, so the suite sees only the `cfg` surface
# the compiler was asked to build. On the host that surface has no
# `#[cfg(windows)]` item in it: the compiler removes those before any lint
# runs, which is why the host pass alone left Windows-only code unscored after
# Clippy's `cognitive_complexity` was retired (issue #738). Asking for the
# Windows target keeps them, so the same suite, the same `dylint.toml`
# threshold, and the same macro-aware scoring reach the code that runs on
# Windows only. Cross-checking needs the target's `rust-std` and no linker,
# because `cargo check` does not link.
#
# The assignment is `STRICT_RUSTFLAGS` alone for the same reason the host pass
# uses it: Whitaker runs on its installer-managed toolchain, not this
# repository's.
WINDOWS_TARGET ?= x86_64-pc-windows-msvc

lint-whitaker-windows: check-whitaker-windows-target ## Score the Windows-only cfg surface with Whitaker
	RUSTFLAGS="$(STRICT_RUSTFLAGS)" $(WHITAKER) --all -- \
		--workspace --all-targets --all-features --target $(WINDOWS_TARGET)

# The suite's toolchain is the installer's, not this repository's, so the
# target's `rust-std` has to be added to that toolchain rather than to the pin
# in `rust-toolchain.toml`. Split into an install step and a check step for the
# same reason `install-build-tools` and `check-build-tools` are split: a gate
# reports a missing prerequisite instead of reaching the network on its own.
#
# `WHITAKER` is passed so the installer is the one staged beside that launcher,
# which is the installation the pass above will use. Reading `PATH` instead
# would survey whatever `whitaker-installer` resolves to, which a launcher
# override need not share.
install-whitaker-windows-target: ## Install the Windows rust-std for Whitaker's toolchain
	$(UV_GATE) script -- scripts/whitaker_windows_target.py install --target $(WINDOWS_TARGET) --launcher $(call shell_quote,$(WHITAKER))

check-whitaker-windows-target: ## Verify Whitaker's toolchain can build the Windows target
	$(UV_GATE) script -- scripts/whitaker_windows_target.py check --target $(WINDOWS_TARGET) --launcher $(call shell_quote,$(WHITAKER))

# The gate is only worth its runtime if it can still fail. This runs the same
# command against a two-function fixture: the in-limit example must pass, and
# the over-limit example, enabled by a Cargo feature, must be reported.
#
# `WHITAKER` is passed through so an override selects the same launcher here as
# in the pass above; otherwise a caller who points the gate at another
# installation would have the self-test validate whichever `whitaker` PATH
# resolves, which may be a different one.
check-windows-complexity-gate: check-whitaker-windows-target ## Prove the Windows complexity gate passes and fails as specified
	$(UV_GATE) script -- scripts/verify_windows_complexity_gate.py --whitaker $(call shell_quote,$(WHITAKER)) --target $(WINDOWS_TARGET)

# The inventory is discovered inside the recipe and handed over NUL-separated.
# `$(shell ...)` splits on whitespace and has no way to quote a path, so a file
# named `local helper.py` would reach interrogate as two arguments; `xargs -0`
# execs the command directly instead of re-parsing. `xargs` may still split a
# large inventory into batches.
#
# `--fail-under 100` alone is not enough: interrogate rounds the coverage
# percentage to the precision of the threshold before comparing it, so a run
# missing one docstring in 2000 reports `100.0%` and passes. The gate therefore
# also reads the summary's TOTAL row and fails on any `Miss`. That column is an
# exact count and does not depend on rounding. Every TOTAL row is summed, since
# a batched run reports one per batch and the first batches may include the
# missing item while the last one does not.
#
# Discovery writes to a file rather than straight into the pipe: a pipeline
# reports the status of its last command, so a failing `git ls-files` would
# otherwise let an empty batch pass the gate. `set -e` aborts the recipe on a
# discovery failure, and `--` stops a leading `-` in a filename being read as
# an option.
#
# An empty inventory is a pass, and `interrogate` is not invoked at all for it:
# that is what keeps the TOTAL check below from misreading "nothing was
# scanned" as "the summary is missing". The report is kept rather than streamed
# so the TOTAL row can be read after interrogate finishes, and a failing run
# still prints its output before the recipe exits. `xargs` runs from inside this
# shell so the workflow contracts can override `UV_RUN` without a recursive make.
docstring-coverage: ## Require complete docstrings for every Python source file
	set -eu; \
	inventory=$$(mktemp); \
	report=$$(mktemp); \
	trap 'rm -f "$$inventory" "$$report"' EXIT; \
	$(GIT) ls-files -z --cached --others --exclude-standard -- '*.py' '*.pyi' \
		> "$$inventory"; \
	if [ -s "$$inventory" ]; then \
		status=0; \
		xargs -0 $(UV_RUN) interrogate -v --fail-under 100 --ext pyi \
			--no-color -- < "$$inventory" > "$$report" || status=$$?; \
		cat "$$report"; \
		if [ "$$status" -ne 0 ]; then exit "$$status"; fi; \
		awk -F'|' '$$2 ~ /TOTAL/ { \
			column = $$4; \
			gsub(/ /, "", column); \
			missing += column; \
			found = 1; \
		} END { \
			if (!found) { \
				print "docstring-coverage: no TOTAL row in interrogate output" \
					> "/dev/stderr"; \
				exit 1; \
			} \
			if (missing != 0) { \
				printf "docstring-coverage: %s undocumented item(s)\n", \
					missing > "/dev/stderr"; \
				exit 1; \
			} \
		}' "$$report"; \
	fi

typecheck: check-build-tools ## Typecheck workspace (cargo check)
	$(GATE_RUSTFLAGS) $(CARGO) check --workspace --all-targets --all-features $(BUILD_JOBS)

# Builds every target on the declared MSRV, and runs nothing: a build proves the
# code compiles and links for the oldest compiler the crates promise to support,
# and the `build-test` job has already established behaviour on the pinned
# toolchain. It is stronger than the estate's `cargo check --all-targets` cost
# rule and still no second test run (a deliberate choice, recorded in the
# developers' guide). The MSRV is a stable toolchain, which refuses the
# standard's nightly-only flags, so `RUSTFLAGS` is assigned to displace the
# configuration's `rustflags` tables rather than inherit them.
msrv-build: ## Build every target on the declared MSRV toolchain (no tests)
	RUSTFLAGS="$(STRICT_RUSTFLAGS)" $(CARGO) +$(MSRV) build --workspace --all-targets --all-features $(BUILD_JOBS)

install-build-tools: ## Install the pinned mold linker and the pinned toolchain
	@scripts/install-build-tools.sh

check-build-tools: ## Check the mold linker and toolchain prerequisites
ifeq ($(BUILD_STANDARD),1)
	@scripts/check-build-tools.sh
else
	@echo 'build-tools: BUILD_STANDARD=$(BUILD_STANDARD); the build standard is off, nothing to check'
endif

install-markdown-tools: ## Install the pinned Markdown formatter (mdtablefix)
	$(CARGO) install mdtablefix --version $(MDTABLEFIX_VERSION) --locked

fmt: ## Format Rust and Markdown sources
	$(CARGO) fmt --all
	@$(MDTABLEFIX_GUARD)
	$(MDTABLEFIX) --in-place $(MDTABLEFIX_SELECT) $(MDTABLEFIX_RULES)
	@unset FORCE_COLOR; $(MDLINT) --fix "**/*.md"

check-fmt: ## Verify formatting
	$(CARGO) fmt --all -- --check
	@$(MDTABLEFIX_GUARD)
	$(MDTABLEFIX) --check $(MDTABLEFIX_SELECT) $(MDTABLEFIX_RULES)

markdownlint: ## Lint Markdown files and enforce en-GB-oxendict spelling
	$(MDLINT) "**/*.md"
	$(MAKE) spellcheck

spellcheck: ## Enforce en-GB-oxendict (Oxford) spelling over Markdown prose
	$(TYPOS_CONFIG_BUILDER) gate --repository .

# The shared AGENTS.md spelling block tells agents to run `make spelling`.
spelling: spellcheck ## Alias for spellcheck

nixie:
	$(NIXIE) --renderer merman

powershell-wrapper-validate: ## Validate PowerShell wrapper output (Windows only)
ifeq ($(OS),Windows_NT)
	$(POWERSHELL) -File scripts/validate_powershell_wrapper.ps1
else
	@echo "Skipping PowerShell wrapper validation (not Windows)."
endif

publish-check: ## Run Lading publish pre-flight checks
	$(LADING) publish $(PUBLISH_CHECK_FLAGS) --workspace-root $(CURDIR)

# A publish dry run only means something at a version the registry does not
# hold: `cargo package` verifies each crate against the registry's copy of its
# siblings, and between releases the workspace carries API those copies lack.
# So this target first bumps the checkout to the next unpublished version.
# The bump is ephemeral. It rewrites the working tree of the checkout it runs
# in and nothing else: it is never committed, pushed or tagged, and it adds no
# changelog entry. Do not run it in a checkout with changes to keep.
# The recipe must not name `$(MAKE)`: make runs such a line even under
# `--dry-run`, which would bump the checkout of anyone only printing it.
publish-dry-run: ## Bump to an unpublished version, then run the publish pre-flight and dry run
	version=$$($(PYTHON) scripts/next_publish_version.py) && \
	echo "Bumping this checkout to $$version for the dry run (never committed)" && \
	$(PYTHON) scripts/bump_version.py "$$version" && \
	$(LADING) publish $(PUBLISH_CHECK_FLAGS) --workspace-root $(CURDIR) && \
	packages=$$($(PYTHON) scripts/next_publish_version.py --packages) && \
	$(CARGO) package --allow-dirty --registry crates-io $$packages

help: ## Show available targets
	@grep -E '^[a-zA-Z_-]+:.*?##' $(MAKEFILE_LIST) | \
	awk 'BEGIN {FS=":"; printf "Available targets:\n"} {printf "  %-20s %s\n", $$1, $$2}'

YAMLLINT ?= yamllint
ACTIONLINT ?= actionlint

# yamllint reads `.yamllint.yml`, which extends `.yamllint-estate.yml`, and
# resolves that path against the working directory, so it runs from the root.
yamllint: ## Lint every tracked YAML file strictly
	git ls-files --cached -- '*.yml' '*.yaml' >/dev/null
	git ls-files -z '*.yml' '*.yaml' | xargs -0 -r $(YAMLLINT) --strict --

actionlint: ## Lint the GitHub Actions workflows, including their shell scripts
	$(ACTIONLINT)
