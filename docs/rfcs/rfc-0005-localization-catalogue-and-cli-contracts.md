# RFC 0005: Localization catalogue and CLI contracts

## Preamble

- **RFC number:** 0005
- **Status:** Proposed
- **Created:** 2026-11-30

## 1. Summary

Use Netsuke's command-line interface (CLI), catalogue audits, plural tests, and
release-help integration to define Phase 11's localization acceptance
contracts. Preserve actual parser behaviour, existing message identifiers,
typed interpolation arguments, and machine-readable fields. Measure direct
translation coverage independently of successful fallback rendering.

[RFC 0004](rfc-0004-localization-lifecycle-and-composition.md) defines locale
selection, lifecycle, composition, and reporting. This RFC defines the text and
metadata those primitives consume. Together they inform
[CLI localization design](../cli-localization-design.md) and
[Phase 11](../roadmap.md#11-promote-and-widen-the-cli-localization-surface).
All new requirements remain proposed work until their acceptance criteria pass.

## 2. Evidence and current state

The source snapshots below record the evidence reviewed on 2026-11-30.

| Consumer           | Evidence                                                                                                                                                                                                         | Requirement contributed                                                                                                                       |
| ------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------- |
| Netsuke            | Typed CLI validators, empty-value workarounds, and a layered localizer compensate for gaps in generic Clap error rendering.[^1]                                                                                  | Preserve specific validation reasons, empty and non-Unicode inputs, rich context, and consumer translations.                                  |
| Netsuke            | Its release-help adapter composes the real parser with configuration metadata and custom Fluent identifiers. ADR-0016 records incorrect invented flags and omitted parser flags in earlier generated output.[^2] | Use actual mounted command metadata, including parser-only and flattened arguments; keep runtime and release-help argument contracts aligned. |
| Weaver             | Command metadata carries explicit summary/help identifiers and projects into recursive help and manual-page metadata.[^3]                                                                                        | Preserve custom namespaces and nested command metadata across renderers.                                                                      |
| Spycatcher harness | Its adapter already calls promoted `LocalizeCmd` and parser helpers, while retaining `cli.<command>` identifiers and per-command `$binary`/`$version` arguments.[^4]                                             | Treat identifier, argument, and single-localization behaviour as compatibility contracts.                                                     |
| podbot             | Separates CLI types from configuration, fixes accepted enum tokens, and forwards trailing `exec` arguments. It has no Fluent catalogue in the inspected tree.[^5]                                                | Support a prospective parser-only adopter without translating grammar, domain values, or forwarded arguments.                                 |
| theoremc           | Uses promoted parsing with `NoOpLocalizer`, flattened globals, and a Cargo wrapper. Its existing diagnostics have stable codes; structured localization arguments and translated catalogues remain planned.[^6]  | Cover mounted paths and flattened groups; keep machine codes, exit classes, and structured fields invariant under translation.                |

_Table 1: Consumer evidence and resulting compatibility requirements._

Netsuke audits its catalogue registry against release metadata, checks five
message-key tables for missing and orphan entries, and compares interpolation
variables. Its audit parser deliberately recognizes a subset of Fluent and
coalesces repeated message declarations; it is not a complete syntax or
duplicate-definition validator. Phase 11 must preserve those useful checks and
close those gaps rather than copying the scanner.[^7]

OrthoConfig already generates localization constants for own configuration
fields and an opt-in standalone declaration artefact. The mounted documentation
intermediate representation (IR) owns contextual command paths; flattened
fields remain a documented gap. ADR-0011's opt-in emission and ADR-0015's
shared identifier owner remain in force.[^8]

## 3. Requirements

### 3.1. C1: Preserve diagnostic semantics while translating prose

The widened Clap matrix must explicitly classify every variant in each verified
supported dependency source. Translated entries name stable identifiers;
display-only entries retain Clap's help/version behaviour and exit status.
`DisplayHelpOnMissingArgumentOrSubcommand` stays translated through the
existing missing-subcommand identifier and keeps its error exit status, so
current non-English overrides continue to apply. Help-on-missing-input must not
accidentally become a successful `--help` request. Unknown future variants
retain the original error and produce a bounded coverage report.

Validate source identity, variant membership, uniqueness, and classification in
the workspace/release gate. A table length alone can hide a duplicate and a
missing variant. A workspace lockfile or package build script does not prove
which dependency a downstream workspace resolves. Any stronger consumer-build
guarantee requires its own demonstrated mechanism; it is not an assumption of
this RFC.

Preserve error kind, typed source/context, suggestions, usage, styling, output
stream, and exit code where the selected public error API promises them. A
missing translation or formatting failure retains a usable original diagnostic.
Successful localization must not replace an option-specific validator reason
with generic prose. Parsing and `FromArgMatches` conversion each localize an
error exactly once.[^1][^4]

Treat an empty value as a supplied value, distinct from absent context. Test
`--flag=`, `--option=`, repeated and multi-value contexts, and native
non-Unicode path input. Forward numeric counts as numeric Fluent arguments.
Keep Netsuke's local workarounds until these tests demonstrate replacement
parity; preserve its non-English error overrides when upstream adds English
defaults.

The current adapter rebuilds translated errors with `Error::raw`, preserving a
rendered tail but discarding internal context. The earlier design's proposed
`insert(ContextKind::Custom, ...)` plus `Error::format` cannot replace the
message: the inspected Clap 4.6.7 `RichFormatter` never reads that context
slot, and the public formatting method does not set a replacement message.[^9]

Task 11.2.2 must first select a supported eager-rendering or formatter strategy
and establish its compatibility boundary. If preserving structured context
requires an additive return type or upstream change, record that decision
before implementation. Do not claim the existing `clap::Error` return type
already supports the proposed contract. Keep the current helpers available
during migration; no removal version is implied.

### 3.2. C2: Inventory the mounted parser and its interpolation contracts

Build the authoritative command inventory from the actual mounted command tree
and its explicit metadata mappings. Preserve argument identifiers, spellings,
aliases, order, action, accepted values, and positional/trailing semantics.
Flattened groups inherit their parent's command path. Cargo entry wrappers must
not duplicate a path segment or alter the downstream command's identity.
Netsuke and theoremc supply concrete fixtures for these cases.[^2][^6]

Allow applications to retain custom message identifiers rather than renaming
their catalogues to the generated convention. Reuse the existing normalizer and
metadata traversal. A parser-only integration must not require `Deserialize`,
configuration loaders, or invented defaults solely to obtain localization
identifiers. Coordinate any derive extension with Phase 12.3's standalone docs
pipeline; runtime command composition and caller-supplied metadata can land
independently.

Join the mounted inventory with optional standalone declaration artefacts for
source spans. Do not mistake standalone paths for mounted paths or silently
drop parser-only arguments, help topics, or conditional subcommands. Mark
unsupported metadata explicitly. Preserve the rule that command-tree fallback
for missing-subcommand diagnostics lists visible direct children only, while
nonempty Clap-supplied context remains authoritative.[^10]

Each message contract records its identifier, origin, required interpolation
names, and known argument types. Command-copy providers must supply arguments
consistently in runtime help and generated documentation, or declare separate
message contracts. Spycatcher requires each command's own `$binary` and optional
`$version`; Netsuke's usage template requires variables that the release-help
renderer currently does not provide.[^2][^4]

Define the synopsis contract before removing Netsuke's fallback: either the
renderer supplies the declared variables or metadata selects a distinct
variable-free synopsis. Key presence alone does not establish renderability.
Compare inventory and runtime lookups in both directions, with explicit
exclusions for surfaces such as built-in help/version flags that the current
walker does not localize.

Application message tables must also enter the inventory through an explicit
input. Generated CLI metadata cannot enumerate Netsuke's manifest, shell, and
runtime diagnostic vocabulary or theoremc's planned library diagnostics.
Product message names and English fallback prose remain application-owned.

### 3.3. C3: Audit direct catalogues independently of fallback

`cargo orthohelp i18n list-ids` must combine the mounted command inventory,
explicit application/library messages, and available declaration provenance.
Its Fluent stub output must parse and carry explicit incomplete markers. Bare
`key =` entries are not valid completed message values, and a parseable
placeholder must not count as a completed translation.

`cargo orthohelp i18n coverage --locale <tag>` measures the named catalogue
against the declared required inventory. It must not silently substitute a
different catalogue or count source-language/default fallback as direct
coverage. Report the requested tag, inspected catalogue, required denominator,
directly valid entries, incomplete entries, and fallback-served entries
separately. An unavailable catalogue or unknowable coverage is an explicit
outcome, not 100 per cent coverage. Define zero-inventory and threshold
handling in the command contract before implementation.

The strict audit must:

- Parse complete Fluent syntax using the shared author-ID normalization rules,
  retaining original source locations for diagnostics. Detect duplicate
  declarations and normalized-identifier collisions within a resource layer;
  explicit overrides across ordered layers remain legal.
- Check missing and orphan message values, message/term references, and the
  declared interpolation contract. Distinguish an attribute-only message from a
  message with a renderable value. Keep intentional empty-string values
  distinct from absent values and incomplete stubs. Resolve references within
  the bundle that formats the containing message; an independent localizer
  fallback layer cannot satisfy those references.
- Validate required variable names and declared numeric/text expectations.
  Allow documented locale-specific grammatical structure; never require every
  locale to copy English plural branches. An explicitly reviewed contract
  exception must be visible in the report.
- Compare runtime catalogue registration with release/build locale metadata.
  Require equal membership and no duplicates; check ordering where the
  application declares order semantically significant, as Netsuke does.
- Report all independent catalogue findings deterministically, with stable
  categories and source locations in human and JavaScript Object Notation
  (JSON) output. A failure to read inputs or establish the inventory fails the
  audit rather than producing an empty successful report.

Use the declared contract and catalogue structure for coverage. Exercise real
rendering with representative typed arguments to verify formatting separately;
neither a fallback-enabled `lookup()` nor a fabricated all-string argument map
can establish both properties. Keep structural audit and runtime
`FormattingIssueReporter`/missing-translation evidence complementary.

### 3.4. C4: Preserve plural, bidirectional, and machine-output semantics

Netsuke's typed `Count` arguments and plural tests check branch identity across
catalogues, including exact numeric selectors such as `[0]`. A nonempty result
or visible numeral would miss a regression that selects `*[other]` for every
count. Preserve numeric arguments through adapters and fallbacks, and test
actual branch selection for representative plural systems.[^11]

Include Arabic, Persian, and Hebrew fixtures with mixed-direction technical
tokens and interpolated values. Preserve Fluent's configured isolation
behaviour and the translator's direction controls through composition and the
optional bridge. Netsuke's fragment-direction tests inform these fixtures; they
do not establish a general Unicode bidirectional renderer or justify prefixing
every translated string with a direction mark.[^12]

Keep accepted command names, flags, enum values, configuration keys, schema
keywords, diagnostic codes, and machine status values stable. Podbot's enum and
trailing-command vocabulary and theoremc's machine-output design supply
specific compatibility fixtures.[^5][^6] Render the same diagnostic in two
locales and compare the invariant machine fields, source locations, and exit
classification. Only declared human-text fields may differ; complete JSON
documents need not be byte-identical when they include localized messages.

Do not require OrthoConfig to ship Netsuke's 35 translations, own product
glossaries, or generate translation prose. This RFC specifies the mechanics and
evidence that let applications maintain those resources.

## 4. Acceptance and roadmap traceability

| Requirement | Required evidence                                                                                                                                                                                                                                           | Phase 11 work                                            |
| ----------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------- |
| C1          | Verified variant set with duplicate/missing-entry controls; empty-value, validator, non-Unicode, suggestion, styling, conversion, exit, and stream cases; original error survives a failed translation.                                                     | 11.2.1, 11.2.2, 11.2.3, and 11.2.5                       |
| C2          | Netsuke parser-only selectors and help topics, Weaver nested metadata, Spycatcher custom IDs/arguments, theoremc flattened globals/Cargo wrapper, and a podbot-shaped parser without config derives; inventory matches both runtime and release-help usage. | 11.5.2, 11.6.2, and 11.6.3; shared derive work in 12.3.1 |
| C3          | Negative fixtures for fallback-masked gaps, malformed Fluent, duplicate and normalized-colliding IDs, orphan/missing entries, variable mismatch, incomplete stubs, and registry drift; deterministic reports and threshold outcomes.                        | 11.5.2, 11.5.3, and 11.6.1                               |
| C4          | Numeric versus string-count controls select distinct expected branches; representative right-to-left text retains isolation; changing human locale leaves parser and machine contracts unchanged.                                                           | 11.3.4, 11.4.2, 11.5.3, and 11.7.4                       |

_Table 2: Acceptance evidence and delivery ownership._

## 5. Compatibility and migration

Preserve existing identifier spellings and application overrides. The shared
generated convention remains the default; explicit mappings provide migration
compatibility. Ship mounted inventory and audit tooling independently of
per-field embedded defaults and the optional loader bridge.

Netsuke's adoption removes its empty-context patch, generic chaining wrapper,
hand-maintained CLI inventory, and subset audit only when the corresponding
replacement demonstrates parity. Some application message declarations,
catalogue policy, diagnostic mapping, and release-specific metadata remain.
Weaver retains its command model and full configured locale. Spycatcher keeps
its compatibility traversal until identifiers and arguments match; a loader
bridge does not itself replace `localize_harness_error`.

Use podbot as a prospective localization fixture and theoremc as an existing
parser-helper consumer with planned translated diagnostics. Their examples must
not imply that either has already shipped the full proposed feature set.

Coordinate the matrix acceptance with
[PR #588](https://github.com/leynos/ortho-config/pull/588), which remains open
at this review. Keep its implementation status separate from these
requirements. Do not deprecate existing public error helpers or remove
downstream wrappers on the strength of this documentation change alone.

## 6. Alternatives and outstanding decisions

Fallback-enabled runtime lookup makes a convenient smoke test but conceals
translation gaps; retain it alongside a direct-catalogue audit. Copying
Netsuke's source scanner would retain its syntax and duplicate-detection gaps;
use the Fluent parser and shared normalization. Requiring new configuration
derives on every parser would couple unrelated models; reuse mounted metadata
and the Phase 12.3 pipeline.

Before stabilizing the tooling, settle the versioned inventory/report envelope,
its explicit application-message input, placeholder marker, zero-inventory
behaviour, and reviewed variable-contract exceptions. Before 11.6.3, settle the
smallest custom-ID and interpolation seam shared by runtime and documentation.
Before 11.2.2, demonstrate a compatible rich-error strategy against the pinned
Clap API. These decisions must satisfy the acceptance table rather than merely
rename today's wrappers.

[^1]: Netsuke at `a9de892694f8fdcf73622b599128350d9efdb00d`:
    [parser and validators](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/src/cli/parser/mod.rs)
    and [empty-context workaround](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/src/cli/localization/mod.rs).

[^2]: Netsuke's
    [release-help adapter](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/src/cli/release_help/mod.rs),
    [parser shape](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/src/cli/command.rs),
    and [ADR-0016](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/docs/adrs/adr-0016-public-cli-metadata-source-of-truth.md).

[^3]: Weaver at `d046c819f74ebd402df6102f9663285fe931ba5b`:
    [command metadata](https://github.com/leynos/weaver/blob/d046c819f74ebd402df6102f9663285fe931ba5b/crates/weaver-cli/src/command_ir/mod.rs)
    and [help projection](https://github.com/leynos/weaver/blob/d046c819f74ebd402df6102f9663285fe931ba5b/crates/weaver-cli/src/help_metadata.rs).

[^4]: Spycatcher harness at `454f091af04356dc5f5dbe32b3dd4adc51dba4de`:
    [compatibility adapter](https://github.com/leynos/spycatcher-harness/blob/454f091af04356dc5f5dbe32b3dd4adc51dba4de/src/cli/localize_cmd.rs)
    and [identifier, argument, and conversion tests](https://github.com/leynos/spycatcher-harness/blob/454f091af04356dc5f5dbe32b3dd4adc51dba4de/tests/cli_localize_cmd_compat.rs).

[^5]: podbot at `a9b7f93012b2258e0ce280d71f4e01d43f011d4c`:
    [CLI tokens and trailing arguments](https://github.com/leynos/podbot/blob/a9b7f93012b2258e0ce280d71f4e01d43f011d4c/src/cli/mod.rs)
    and [configuration model](https://github.com/leynos/podbot/blob/a9b7f93012b2258e0ce280d71f4e01d43f011d4c/src/config/types.rs).

[^6]: theoremc at `cd2cffa13614555bb2aaf369a0714782b3e9d256`:
    [CLI](https://github.com/leynos/theoremc/blob/cd2cffa13614555bb2aaf369a0714782b3e9d256/crates/cargo-theorem/src/cli.rs),
    [metadata and parsing tests](https://github.com/leynos/theoremc/blob/cd2cffa13614555bb2aaf369a0714782b3e9d256/crates/cargo-theorem/src/cli_tests.rs),
    [current schema diagnostics](https://github.com/leynos/theoremc/blob/cd2cffa13614555bb2aaf369a0714782b3e9d256/crates/theoremc-core/src/schema/diagnostic.rs),
    [proposed library localization](https://github.com/leynos/theoremc/blob/cd2cffa13614555bb2aaf369a0714782b3e9d256/docs/adrs/adr-0002-library-first-internationalization-and-localization-with-fluent.md),
    and [machine-output contract](https://github.com/leynos/theoremc/blob/cd2cffa13614555bb2aaf369a0714782b3e9d256/docs/cargo-theorem-cli-design.md#82-human-and-machine-output).

[^7]: Netsuke's
    [audit entry point](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/build_l10n_audit/mod.rs),
    [comparison rules](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/build_l10n_audit/compare.rs),
    and [subset Fluent scanner](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/build_l10n_audit/ftl.rs).

[^8]: [ADR-0011](../adrs/adr-0011-opt-in-identifier-artefact-emission.md),
    [ADR-0015](../adrs/adr-0015-localization-runtime-boundary.md), and
    [completed 11.1.3 record](../execplans/11-1-3-ortho-config-localization-trait-and-derive-emission.md).

[^9]: [Current OrthoConfig error adapter](https://github.com/leynos/ortho-config/blob/6b43594120e48dafc2f8dc7e516ea154923b6ba2/ortho_config/src/localizer/clap_error.rs);
    Clap 4.6.7 at `13f2db5072d600c11d8d6298e4e9ba53ffc6c1ab`:
    [formatter](https://github.com/clap-rs/clap/blob/13f2db5072d600c11d8d6298e4e9ba53ffc6c1ab/clap_builder/src/error/format.rs)
    and [error API](https://github.com/clap-rs/clap/blob/13f2db5072d600c11d8d6298e4e9ba53ffc6c1ab/clap_builder/src/error/mod.rs).

[^10]: [Current visible-subcommand contract](https://github.com/leynos/ortho-config/blob/6b43594120e48dafc2f8dc7e516ea154923b6ba2/ortho_config/src/localizer/clap_error.rs).

[^11]: Netsuke's
    [typed message arguments](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/src/localization/mod.rs)
    and [plural-selection tests](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/tests/localization_plural_tests.rs).

[^12]: Netsuke's
    [direction tests](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/tests/locale_direction_tests.rs)
    and [catalogue contracts](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/tests/locale_catalogue_tests.rs).
