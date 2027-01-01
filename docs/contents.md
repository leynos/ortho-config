# Documentation contents

- [Documentation contents](contents.md): start here to find the repository's
  documentation set.

## Primary guides

- [User's guide](users-guide.md): use OrthoConfig in application and library
  code, including configuration loading, merge behaviour, generated
  documentation metadata, skill-manifest validation, and error handling.
- [Developer's guide](developers-guide.md): maintain and extend this
  repository, including build, test, lint, release, and contribution workflows.
- [cargo-orthohelp policy and agent-context API guide](cargo-orthohelp-api-guide.md):
  construct and serialize the agent-native policy-report and command-context
  contracts.
- [Repository layout](repository-layout.md): understand where source code,
  tests, fixtures, generated artefacts, plans, and long-lived references live.

## Product and architecture

- [Design Document: The `OrthoConfig` Crate](design.md): understand the core
  crate architecture, configuration model, merge pipeline, localization
  strategy, and future extension points.
- [Agent-native CLI assistance design](agent-native-cli-design.md): use the
  canonical agent-native command-contract and boundary document for the
  metadata surfaces, policy model, and consumer application responsibilities.
- [OrthoConfig IR documentation design for cargo-orthohelp](cargo-orthohelp-design.md):
  understand the documentation intermediate representation (IR), bridge
  pipeline, localized reference generation, PowerShell help, and future
  agent-context output.
- [Check and gen command amendment](cargo-orthohelp-check-gen-design.md):
  review roadmap 7.2.9's explicit operations, deprecated aliases, policy
  coverage, and parallel-delivery cross-over with 7.2.3.
- [Roadmap](roadmap.md): track active future work, numbered after the archived
  v0.8.0 roadmap.

## Decisions and archives

- [ADR-0001: Replace `serde_yaml` with `serde-saphyr`](adrs/adr-0001-replace-serde-yaml-with-serde-saphyr.md):
  review the accepted YAML parser replacement and migration consequences.
- [ADR-0002: Replace `cucumber-rs` with `rstest-bdd`](adrs/adr-0002-replace-cucumber-with-rstest-bdd.md):
  review the accepted behavioural testing migration and expected workflow.
- [ADR-0003: Define schema ownership for agent-native contracts](adrs/adr-0003-define-schema-ownership-for-agent-native-contracts.md):
  review the accepted ownership split for documentation IR, agent context, and
  policy reports.
- [ADR-0004: Cargo external-subcommand entry-point architecture](adrs/adr-0004-cargo-external-subcommand-entry-point.md):
  review the accepted Cargo dispatch boundary and wrapper shape.
- [ADR-0005: Subcommand docs companion trait](adrs/adr-0005-subcommand-docs-companion-trait.md):
  review the accepted companion trait for recursive subcommand documentation
  metadata.
- [ADR-0006: Identifier-derivation panics](adrs/adr-0006-identifier-derivation-panics.md):
  review the accepted panic-on-collision and panic-on-unrepresentable-segment
  contract for `message_id_for` and `LocalizeCmd::localize`.
- [ADR-0007: Downstream context command naming](adrs/adr-0007-downstream-context-command-naming.md):
  review the accepted `context --json` downstream command convention and `kind`
  discriminator rule for agent-context payloads.
- [ADR-0008: Opt-in agent-native policy configuration][adr-0008]:
  review the accepted 7.1.1 policy configuration surface, the enforcement and
  advertisement defaults, the report contract, and the reserved 7.1.2 seam.
- [ADR-0009: Place the Linux build-test leg on Ubicloud][adr-0009]:
  review the accepted runner size, fork fallback, platform-based check names,
  and pre-coverage disk discard for the Linux `build-test` leg.
- [ADR-0010: Behavioural metadata attribute surface](adrs/adr-0010-behavioural-metadata-attribute-surface.md):
  review the accepted 7.2.1 `behaviour(...)` derive attribute, the no-inference
  rule, the pinned bypass and dry-run flag grammar, and the
  `agent-native.behaviour.*` rule set.
- [ADR-0011: Opt-in identifier artefact emission](adrs/adr-0011-opt-in-identifier-artefact-emission.md):
  review the guarded build-time export for derived CLI identifiers.
- [ADR-0012: Profile selection and layering](adrs/adr-0012-profile-selection-and-layering.md):
  review the decision for optional profile overlays, the five-tier merge order,
  stateless selection, and the opt-in profile contract.
- [ADR-0013: Optional-value boolean CLI metadata](adrs/adr-0013-optional-value-boolean-cli-metadata.md):
  review the accepted `value_optional` marker, the documentation IR version
  bump, and the rejected alternatives for expressing the new boolean flag
  surface.
- [ADR-0014: Documentation build and process ownership](adrs/adr-0014-documentation-build-ownership.md):
  review the test-only build-cache ownership, process supervision, and timeout
  policy for executable documentation.
- [ADR-0015: Reusable localization runtime](adrs/adr-0015-localization-runtime-boundary.md):
  review the reusable localization boundary, compatibility defaults, and shared
  identifier owner.
- [ADR-0016: Dual-renderer metadata surface](adrs/adr-0016-dual-renderer-metadata-surface.md):
  review the accepted `renderer(...)` derive group, the per-command human and
  machine records, the role-specific legacy support defaults, and the width
  encoding.
- [ADR-0017: Import consumer-side prover tooling](adrs/adr-0017-consumer-side-prover-tooling.md):
  review the pinned Kani and Verus boundary, the bundled-solver decision, the
  opt-in integration evidence, and the limits of a fixture proof.
- [ADR-0018: Adopt a dated nightly and the development build standard](adrs/adr-0018-adopt-a-dated-nightly-and-the-development-build-standard.md):
  review the pinned dated nightly, the Cargo defaults restated in Make recipes,
  the routes kept outside the standard, and build-tool provisioning.
- [ADR-0019: Use Cranelift for development builds](adrs/adr-0019-use-cranelift-for-development-builds.md):
  review the dev-fast backend, `-Zthreads=8`, the unwind-dependent test route,
  and the LLVM coverage exception.
- [ADR-0020: Newtypes for lock evidence](adrs/adr-0020-lock-evidence-newtypes.md):
  review the evidence vocabulary that makes a transposed pid, descriptor,
  device, or inode a compile error, and the rejected newtype crates.
- [ADR-0021: Test seams for the lock diagnostics](adrs/adr-0021-test-seams-for-lock-diagnostics.md):
  review the `ProcFs` and `Clock` traits that make the report's failure
  branches and its settle deadline directly testable, and the rejected
  single-read and mock-crate alternatives.
- [ADR-0022: Verify the coverage target root in use](adrs/adr-0022-verify-the-coverage-target-root.md):
  review the steps that read the chosen root back after both coverage passes,
  the rejection paths their contract suite executes, and the acceptance path
  the hosted Windows leg observes.
- [ADR-0023: Explicit structured-output declarations](adrs/adr-0023-explicit-structured-output-declarations.md):
  review the accepted `output(...)` derive group, the refusal-versus-silence
  distinction, the omission rules for a declared block, and the deferred stream
  framing and numeric exit taxonomy.
- [ADR-0024: Enumerate missing required configuration values](adrs/adr-0024-enumerate-missing-required-values.md):
  review the typed missing-values payload, the opt-in schema composition
  contract, the requiredness matrix, the truthful supply-route rules, and the
  2026-12-31 depth ceiling amendment.
- [ADR-0025: Enumerate missing required values for selected subcommands](adrs/adr-0025-enumerate-missing-values-for-selected-subcommands.md):
  review the loader-scoped supply routes and the widened subcommand merge
  bounds that extend ADR-0024 to selected subcommands.
- [ADR-0026: Profile field redaction](adrs/adr-0026-profile-field-redaction.md):
  review the shared disclosure projection, its boundaries and cache salt, the
  protected-field records, the names-only catalogue, and the Verus model's
  residual testing boundary.
- [ADR-0027: Agent-context summary locale selection](adrs/adr-0027-agent-context-summary-locale-selection.md):
  review the ordered summary-locale preference, the resource-and-build
  acceptance rule, the same-language fallback, and the decision to report the
  choice through tracing rather than a schema field.
- [ADR-0028: Reject scalar–object collisions when merging environment keys](adrs/adr-0028-reject-scalar-object-collisions-when-merging-environment-keys.md):
  review the recursive environment-key merge, the order-independent collision
  diagnostic, and the decision to keep the helper private to `CsvEnv`.
- [ADR-0029: Windows path shapes in injected working directories](adrs/adr-0029-windows-path-shapes-in-injected-working-directories.md):
  review the `is_absolute()` completeness rule, derived discovery's prefix
  anchoring and drive-relative rejection, subcommand discovery's refusal of
  both shapes, and the excluded caller-supplied surfaces.
- [ADR-0030: Derive CLI layer presence from clap value sources](adrs/adr-0030-derive-cli-layer-presence-from-value-sources.md):
  review the sparse per-field layer, the retained command-line and environment
  source policy, and the removal of whole-object default comparisons.
- [ADR-0031: Cargo configuration trust boundary for the release helper](adrs/adr-0031-cargo-configuration-trust-boundary-for-the-release-helper.md):
  review the accepted residual risk when the pinned Lading bump runs Cargo, the
  complete list of configuration sources a maintainer must check, and the
  upstream lading issue that owns any isolation.
- [ADR-0032: Phase 11 localization reference model](adrs/adr-0032-phase-11-localization-reference-model.md):
  review the proposed use of Netsuke's feature set and consumer evidence within
  the existing runtime, configuration, tooling, and application boundaries.
- [ADR-0033: Pre-publication clap coverage gate](adrs/adr-0033-pre-publication-clap-coverage-gate.md):
  review the test-only workspace gate for `ErrorKind` growth, the build-time
  identity mechanism it supersedes, and the limits of the guarantee.
- [ADR-0034: Locale resolution for command-line applications](adrs/adr-0034-locale-resolution-for-command-line-applications.md):
  review the boot and merged moments, the POSIX interpretation, the override
  warning, the tag byte check, and why the trait stays open and opt-in.
- [ADR-0035: Global option glossary lint scope](adrs/adr-0035-global-option-glossary-lint-scope.md):
  review the placement-and-evidence scoping rule, the boolean policy rule, the
  shared exception matcher and diagnostic type, and the limits of what the lint
  can see.
- [ADR-0036: Clap declarations drive the documented CLI surface](adrs/adr-0036-clap-declarations-drive-documented-cli-surface.md):
  review the per-field source rule, positional IR metadata, the subcommand
  environment and file namespaces, and the localization-path choice.
- [ADR-0037: Tie nested build lifetimes to the supervising helper][adr-0037]:
  review the confirmed supervisor-tree teardown, its session and Job Object
  mechanisms, the parent-held lease, and the rejected alternatives for
  parent-death signalling.
- [ADR-0038: Reject a Cargo subcommand wrapper attribute](adrs/adr-0038-reject-cargo-subcommand-wrapper-attribute.md):
  review the estate census, the five-gate rubric, the rejection of the floated
  `cargo_subcommand` syntax, and the revisit trigger for a metadata helper.
- [ADR-0040: Record visible clap choices](adrs/adr-0040-record-visible-clap-choices.md):
  review parser eligibility, precedence and agent compatibility.
- [ADR-0040: Exit-code taxonomy metadata](adrs/adr-0040-exit-code-taxonomy-metadata.md):
  review the keyed numeric exit-code map, duplicate-key decoding, the separate
  static coverage and observed-diagnostic rules, and the adoption path for
  existing declarations.
- [Archived v0.8.0 roadmap](archive/v0-8-0-roadmap.md): review completed
  phases, steps, and tasks from the roadmap that preceded the active
  agent-native plan.

## Requests for comments (RFCs)

- [RFC 0001: Field-level environment aliases](rfcs/rfc-0001-field-level-environment-aliases.md):
  review the proposal to add first-class field-level environment-variable
  aliases and projections, with deterministic intra-environment precedence,
  empty-value handling, and secret-redaction metadata, motivated by the `vk` and
  `podbot` use cases.
- [RFC 0002: Customizable configuration layering policy](rfcs/rfc-0002-config-layer-resolution-policy.md):
  review the proposed generic file-layer resolution policy — ordered explicit
  selectors, multi-scope stacking, and a reusable resolver — with Netsuke as
  the proof case.
- [RFC 0003: Trust-aware policy composition](rfcs/rfc-0003-trust-aware-policy-composition.md):
  review the proposed separation of preference precedence from
  application-defined policy authority, with monotonic policy families,
  explicit delegation, and bounded provenance diagnostics.
- [RFC 0004: Localization lifecycle and composition](rfcs/rfc-0004-localization-lifecycle-and-composition.md):
  review Phase 11's proposed locale selection, boot and terminal outcomes,
  snapshot composition, and reporting requirements against Netsuke, Weaver,
  Spycatcher harness, podbot, and theoremc evidence.
- [RFC 0005: Localization catalogue and CLI contracts](rfcs/rfc-0005-localization-catalogue-and-cli-contracts.md):
  review Phase 11's proposed rich diagnostics, mounted identifiers,
  interpolation contracts, strict catalogue audits, plural behaviour, and
  bidirectional and machine-output invariants.

## Feature and migration notes

- [Clap dispatch and OrthoConfig integration](clap-dispatch-and-ortho-config-integration.md):
  review the design notes for combining `clap-dispatch` with OrthoConfig
  loaders.
- [Clap mangen to cargo-orthohelp migration guide](clap-mangen-cargo-orthohelp-migration-guide.md):
  migrate documentation generation from `clap_mangen` to `cargo-orthohelp`.
- [DDLint gap analysis](ddlint-gap-analysis.md): review historical DDLint
  requirements and how they now inform agent-native command policy.
- [Feedback from hello_world example](feedback-from-hello-world-example.md):
  review historical proposals derived from the example crate.
- [Improved error message design](improved-error-message-design.md): review
  the proposed missing-required-values diagnostic design.
- [Subcommand refinements](subcommand-refinements.md): review historical
  subcommand merge proposals and the later whole-command introspection need.
- [v0.6.0 migration guide](v0-6-0-migration-guide.md): migrate through the
  v0.6.0 changes.
- [v0.7.0 migration guide](v0-7-0-migration-guide.md): migrate through the
  v0.7.0 changes.
- [v0.9.0 migration guide](v0-9-0-migration-guide.md): identify required,
  recommended, and optional changes when upgrading from v0.8.0.
- [v0.10.0 migration guide](v0-10-0-migration-guide.md): adopt injected
  environment sources, parser-faithful clap defaults, optional profile
  overlays, or the Cargo external-subcommand helper while preserving
  process-backed defaults.
- [v0.11.0 migration guide](v0-11-0-migration-guide.md): name the new
  `renderer` field when building documentation IR or `AgentCommand` literals,
  optionally declare how a command renders, collect bridge-cache metrics from
  the CLI, and adopt the shared test subprocess helpers.
- [v0.12.0 migration guide](v0-12-0-migration-guide.md): review nested
  environment keys, missing-value errors, subcommand bounds, and generated
  documentation when upgrading from v0.11.0.
- [Unreleased migration notes](unreleased-migration-notes.md): review the
  forthcoming clap missing-input, translated-inventory, and locale-resolution
  changes, the `PolicyResult` constructors and `replacement` field, and the
  corrected vocabulary advice.
- [v0.13.0 migration guide](v0-13-0-migration-guide.md): build
  `cargo_orthohelp::policy::PolicyResult` findings with constructors.

## Testing and documentation references

- [Behavioural testing with cucumber](behavioural-testing-in-rust-with-cucumber.md):
  review the legacy behaviour-driven development (BDD) approach retained as
  historical reference.
- [Behavioural tests](behavioural-tests.md): understand the current behavioural
  test organization and expectations.
- [Boundary allowance finding](BOUNDARY-ALLOWANCE-FINDING.md): review the
  recorded evidence that the localization boundary contract fails on wall-clock
  deadlines rather than on the dependency closure it asserts.
- [Complexity antipatterns and refactoring strategies](complexity-antipatterns-and-refactoring-strategies.md):
  identify common complexity smells and refactoring responses.
- [Documentation style guide](documentation-style-guide.md): follow the house
  style, document type conventions, Markdown rules, and repository layout
  requirements.
- [Localizable Rust libraries with Fluent](localizable-rust-libraries-with-fluent.md):
  understand the Fluent localization approach used by OrthoConfig.
- [CLI localization surface design](cli-localization-design.md): distinguish
  the shipped parser and identifier helpers from the proposed lifecycle,
  composition, rich diagnostics, optional bridge, and catalogue tooling
  informed by Netsuke's reference model.
- [Reliable testing in Rust via dependency injection](reliable-testing-in-rust-via-dependency-injection.md):
  apply dependency injection patterns in tests.
- [Rstest BDD users guide](rstest-bdd-users-guide.md): use the current
  `rstest-bdd` testing workflow.
- [Rstest BDD v0.6.0 migration guide](rstest-bdd-v0-6-0-migration-guide.md):
  migrate to `rstest-bdd` v0.6.0.
- [Rstest BDD v0.5.0 migration guide](rstest-bdd-v0-5-0-migration-guide.md):
  migrate to `rstest-bdd` v0.5.0.
- [Provenance of the imported
  documents](rstest-bdd-doc-provenance.md): the upstream revision behind the
  imported guides, their checksums, and the link mapping for upstream siblings
  that are not vendored here.
- [Rust doctest dry guide](rust-doctest-dry-guide.md): write maintainable Rust
  doctests.
- [Rust testing with rstest fixtures](rust-testing-with-rstest-fixtures.md):
  structure shared fixtures and parameterized Rust tests.
- [Scripting standards](scripting-standards.md): write project scripts with
  Cyclopts, cuprum, and `pathlib`.
- [Whitaker user's guide](whitaker-users-guide.md):
  usage of the Whitaker lint suite

## Execution plans

- [Phase 11 Netsuke reference model](execplans/phase-11-netsuke-reference-model.md):
  review the evidence, scope, and validation plan for the localization RFC,
  design, and roadmap documentation change.
- [Ship the en-US clap error matrix](execplans/11-2-1-ship-en-us-translations-for-clap-stable-error-matrix.md):
  approval-gated plan for roadmap task 11.2.1, exhaustive translation coverage,
  and the mechanical clap variant-count gate.
- [Add the locale resolver trait](execplans/11-3-1-locale-resolver-trait-and-shipped-implementations.md):
  plan for roadmap task 11.3.1, the boot and merged locale moments, the POSIX
  interpreter, the injected-environment coverage, and the example's adoption.
- [Import Kani and Verus tooling](execplans/import-prover-tools.md): review
  the proposed pinned prover integration and its feature-adoption boundary.

- [Reusable localization runtime][l10n-runtime-plan]:
  extract `ortho_l10n`, preserve compatibility, and verify consumer dependency
  boundaries.
- [ExecPlans directory](execplans/): review living and historical execution
  plans for substantial work.
  - [PowerShell generator with wrapper](execplans/4-1-1-4-power-shell-generator-with-wrapper.md):
    plan for the PowerShell help generator, wrapper module, and validation.
  - [OrthoConfigDocs IR schema in derive macro](execplans/4-1-1-ortho-config-docs-ir-schema-in-derive-macro.md):
    plan for generating documentation IR from the derive macro.
  - [OrthoConfig help bridge pipeline](execplans/4-1-1-ortho-config-help-bridge-pipeline.md):
    plan for the `cargo-orthohelp` bridge pipeline.
  - [Roff generator](execplans/4-1-3-roff-generator.md): plan for generated
    roff man pages.
  - [Reconcile design with actual error surface](execplans/5-1-1-reconcile-design-with-actual-error-surface.md):
    plan for roadmap item 5.1.1 and the documentation alignment required after
    the implemented error model changed.
  - [Retire stale retrospective roadmap items](execplans/5-1-2-retire-stale-retrospective-roadmap-items.md):
    plan for roadmap item 5.1.2, which separates active guidance from
    historical roadmap and design context.
  - [Agent-native documentation index](execplans/5-1-3-agent-native-documentation-index.md):
    plan for roadmap item 5.1.3 and the canonical documentation index and
    repository layout.
  - [Schema ownership ExecPlan](execplans/5-2-1-define-ownership-models.md):
    plan for roadmap item 5.2.1 and its approval gate.
  - [Consumer dependency boundaries](execplans/5-2-3-record-consumer-dependency-boundaries.md):
    plan for roadmap item 5.2.3 and the hard and soft dependency boundaries
    between OrthoConfig, Weaver, and Netsuke.
  - [Recursive documentation metadata](execplans/6-1-1-recursive-doc-metadata-subcommands-values.md):
    plan for recursive subcommand and value metadata in generated command
    documentation.
  - [Downstream context `--json` command naming](execplans/6-2-3-define-downstream-context-json-command-naming.md):
    plan for roadmap item 6.2.3 and the downstream `context --json` command
    naming.
  - [Skill manifest metadata](execplans/6-3-1-skill-manifest-metadata.md):
    plan for roadmap item 6.3.1 and the additive agent-context types that
    model downstream skill manifests.
  - [Skill manifest validation](execplans/6-3-2-skill-manifest-validation.md):
    delivery record for roadmap item 6.3.2, validating manifest claims and
    normalized examples against the complete command contract.
  - [Dual-renderer metadata](execplans/7-2-2-dual-renderer-metadata.md):
    review the approval-gated plan for renderer support, presentation policies,
    and stable protocol fields in roadmap 7.2.2.
  - [Structured output and exit metadata](execplans/7-2-3-structured-output-and-exit-metadata.md):
    review the proposed metadata, lint and exit-contract work for roadmap 7.2.3.
  - [Add exit-code taxonomy metadata](execplans/7-2-5-exit-code-taxonomy-metadata.md):
    review the approved numeric exit-code mapping, the static coverage rule,
    and the observed diagnostic check for roadmap 7.2.5.
  - [Enumerate missing required values](execplans/7-3-1-enumerating-missing-required-values.md):
    review the plan and implementation record for typed missing-value
    diagnostics, schema coverage, and the proof-adoption test in roadmap 7.3.1.
  - [Profile metadata](execplans/9-1-1-profile-metadata.md): plan for roadmap
    item 9.1.1, optional profile selection and layering.
  - [Record clap possible values in the IR](execplans/7-1-4-record-clap-possible-values-in-ir.md):
    implementation and verification record for roadmap item 7.1.4.
  - [Profile redaction metadata](execplans/9-1-2-profile-redaction-metadata.md):
    approval-gated plan for sensitive fields and safe profile-name exposure.
  - [Adopt rstest-bdd v0.5.0](execplans/adopt-rstest-bdd-v0-5-0.md): plan for
    the behavioural testing migration.
  - [Prepare the v0.9.0 user documentation](execplans/prepare-v0-9-0-user-documentation.md):
    plan for the public guides and executable documentation-example contract.
  - [Cargo helper for hand-built clap commands](execplans/8-3-1-ortho-config-cargo-helper-for-hand-built-clap-commands.md):
    plan and implementation record for the Cargo external-subcommand helper.
  - [Derive-friendly Cargo subcommand template](execplans/8-3-2-document-derive-friendly-cargo-subcommand-template.md):
    plan for roadmap item 8.3.2 and its approval-gated documentation examples.
  - [Cargo subcommand wrapper attribute evaluation](execplans/8-3-3-evaluate-cargo-subcommand-wrappers-macro-attribute.md):
    plan and evaluation record for roadmap item 8.3.3, which rejected a derive
    attribute for Cargo external-subcommand wrappers (ADR-0038) and kept the
    helper and documented templates.
  - [Address review findings on PR #509](execplans/harden-lint-subcommand-environment-replay-r2-20260923.md):
    plan and review record for the injected subcommand file-discovery sources
    and their documentation.
  - [Ortho agent CLI roadmap](execplans/ortho-agent-cli-roadmap.md): plan for
    the agent-native documentation and roadmap overhaul.
  - [Boolean CLI overrides](execplans/issue-444-allow-generated-boolean-cli-options-to-override-with-false.md):
    plan for the optional-value boolean flag, the `value_optional` IR marker,
    and the explicit-false override.
  - [Boundary deadline evidence](execplans/harden-boundary-deadline-evidence-20261113.md):
    historical record of the packaging-lease investigation and why the
    boundary preparation step superseded it.
  - [Windows-only complexity coverage](execplans/issue-738-restore-cognitive-complexity-coverage-for-windows-only-rust-code.md):
    plan for scoring `#[cfg(windows)]` code with Whitaker's macro-aware
    cognitive-complexity lint at the Windows target, and for the self-test that
    proves the gate can still fail.

[adr-0008]: adrs/adr-0008-agent-native-policy-configuration.md
[adr-0009]: adrs/adr-0009-linux-build-test-runner-placement.md
[adr-0037]: adrs/adr-0037-tie-nested-build-lifetimes-to-the-supervising-helper.md

[l10n-runtime-plan]:
  execplans/issue-566-extract-reusable-localisation-runtime-into-ortho-l10n.md
