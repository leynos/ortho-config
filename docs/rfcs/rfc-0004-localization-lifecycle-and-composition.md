# RFC 0004: Localization lifecycle and composition

## Preamble

- **RFC number:** 0004
- **Status:** Proposed
- **Created:** 2026-11-30

## 1. Summary

Use Netsuke's localization and internationalization feature set as the
reference model for Phase 11's runtime requirements. Extract reusable locale
selection, snapshot lifecycle, ordered fallback, and reporting contracts.
Applications retain their catalogue policy, configuration discovery, diagnostic
vocabulary, and output routing.

Netsuke supplies working evidence across 35 catalogues, startup and merged
configuration, regional and script variants, and application diagnostics.
Weaver, Spycatcher harness, podbot, and theoremc constrain how far that model
can generalize. A reference model supplies behaviours to preserve and tests to
adapt; it does not prescribe Netsuke's application architecture.

The companion [RFC 0005](rfc-0005-localization-catalogue-and-cli-contracts.md)
defines command-line interface (CLI), catalogue, and translator contracts.
[ADR-0032](../adrs/adr-0032-phase-11-localization-reference-model.md) records
the proposed ownership decision. Neither RFC marks an implementation task
complete or commits a release version.

## 2. Evidence and current state

The evidence below records repository snapshots reviewed on 2026-11-30. The
linked source revisions remain stable when downstream main branches advance.

| Consumer           | Observed state                                                                                                                                                                                                                               | Requirement contributed                                                                                                                    |
| ------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| Netsuke            | Separates startup and merged locale resolution from catalogue negotiation; builds each Fluent bundle with its catalogue's locale; chains a selected catalogue with English fallback.[^1]                                                     | Separate requested and effective locale, injectable policy, explicit lifecycle, and reusable composition.                                  |
| Weaver             | Uses OrthoConfig's native Fluent localizer with en-US resources. Its locale type preserves a complete Best Current Practice 47 (BCP 47) tag alongside a base language identifier, including extension subtags.[^2]                           | Preserve full configured locale identity without forcing a loader bridge or claiming a language identifier represents every BCP 47 locale. |
| Spycatcher harness | Uses OrthoConfig for early CLI localization and an application-owned `i18n-embed` loader after configuration merging. Its library renderer accepts the loader explicitly.[^3]                                                                | Support both phases and an optional adapter to an existing loader; keep library rendering independent of process-global state.             |
| podbot             | Separates its feature-gated Clap parser from its configuration model. It has no Fluent catalogue in the inspected tree.[^4]                                                                                                                  | Keep localization opt-in and preserve parser/configuration ownership; use podbot as a prospective adoption fixture.                        |
| theoremc           | Its CLI uses `NoOpLocalizer` and the promoted parser helpers. Proposed library localization specifies injected context, consumer/default/fallback ordering, and stable machine diagnostics; its localization roadmap remains incomplete.[^5] | Support independent library consumers and deterministic fallback without claiming translated theoremc catalogues already exist.            |

_Table 1: Consumer evidence and its scope._

OrthoConfig already exposes `Localizer`, `FluentLocalizer`, typed Fluent
arguments, and formatting reports through `ortho_l10n`; `ortho_config`
re-exports those types and owns the Clap adapters. ADR-0015 forbids a
dependency from the runtime back to configuration, derives, Figment, or Clap.
Its existing consumer/default bundle composition and identifier normalizer are
the starting point, not APIs to duplicate.[^6]

Netsuke's `LayeredLocalizer` demonstrates ordered fallback but does not forward
`locale()`. Its locale normalizer also strips POSIX modifier suffixes. These
limitations motivate explicit provenance and normalization contracts; they are
not behaviours to standardize.[^1]

## 3. Requirements

### 3.1. R1: Separate preference resolution from catalogue negotiation

Locale selection has three distinct values:

1. The configured preference, including any full locale string the application
   promises to preserve.
2. The language identifier supplied to catalogue negotiation.
3. The selected catalogue locale and ordered fallback catalogue locales.

Expose this distinction without changing the existing `Localizer::locale()`
signature. A supported composition reports its selected primary catalogue
through that method when known; richer selection and lookup reports carry the
requested preference and actual fallback supplier. Unknown metadata stays
unknown. A wrapper must not substitute the requested tag for the catalogue that
supplied a message.

Weaver's `en-US-u-ca-gregory` example must round-trip through its configuration
unchanged. Projection to a base language identifier for Fluent is a separate,
explicit operation. This requirement does not introduce calendar formatting or
mandate another locale library.[^2]

Keep environment and system-locale access injectable. Reuse `EnvSource` where
applicable and accept an explicit system-locale provider or narrow closure. The
opt-in environment resolver evaluates `LC_ALL`, `LC_MESSAGES`, and `LANG` in
order. Document how it treats absent, empty, malformed, `C`, `POSIX`,
encoding-suffixed, and modifier-bearing values. Do not silently discard a
modifier with semantic meaning, such as a script modifier, while claiming to
preserve that meaning. Strict application/CLI validation and tolerant POSIX
normalization have different contracts.

Applications supply early CLI hints and application-specific environment names.
Netsuke's startup order (`--locale`, `NETSUKE_LOCALE`, system locale) and
merged-configuration order become fixture policies, not library defaults. An
early hint must not consume arguments or conceal a later Clap validation error.
Cover `--locale=value`, repeated flags, `--`, and non-Unicode arguments in the
consumer integration fixture. No generic lossy argument scanner becomes a
prerequisite for using the resolver.

Catalogue negotiation must accept application policy for aliases, regional
preferences, scripts, and source locale. Preserve exact matches before applying
that policy. Netsuke's `es-MX` to `es-419`, `pt-AO` to `pt-PT`, `zh-Hant-CN` to
`zh-Hant`, `fr-CA` to `fr`, and `no` to `nb` cases are representative
acceptance fixtures. They do not mandate those choices for other
applications.[^1]

Build each Fluent bundle with the locale of its own catalogue. Never format a
Portuguese fallback catalogue under an unrelated requested locale's plural or
number rules. The factory must accept an application-selected localizer or
catalogue composition; a resource callback that returns only strings for the
requested tag cannot express this contract by itself.

### 3.2. R2: Complete startup explicitly and preserve snapshots

The proposed boot handle has three outcomes:

| Transition from boot                | Meaning                                                                                         | Observable result                                                                            |
| ----------------------------------- | ----------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| Finalize with merged configuration  | Parsing succeeded and the application continues.                                                | A final snapshot reflects the merged preference and selected catalogues.                     |
| Complete a terminal startup outcome | Help, version, parse failure, or another application-defined startup exit ends this invocation. | No configuration read solely to finalize localization; no false missed-finalization warning. |
| Drop without either completion      | The application omitted the lifecycle step.                                                     | A bounded structured diagnostic identifies the unfinished lifecycle.                         |

_Table 2: Boot-handle completion outcomes._

The application obtains the boot snapshot before parsing, then supplies the
merged locale after its own configuration loading. Parsing and previously
rendered errors retain the boot snapshot. Finalization never mutates it in
place. Netsuke and Spycatcher demonstrate the two phases; Netsuke's terminal
startup paths show why finalization cannot be mandatory for every exit.[^3][^7]

Typestate can guide completion of the handle. It cannot prevent cloning an
`Arc` returned during boot, nor make arbitrary `Localizer` implementations
immutable. State the snapshot contract explicitly and test the supplied
implementations. Applications own global installation and request-boundary
swaps. The library must not install a process-global localizer, recorder, or
subscriber.

A failed build returns a usable fallback snapshot plus a structured failure
result. `build_failed()` describes the snapshot on that handle; a successful
final rebuild clears that current failure while the earlier report remains
available to the caller. Attempt construction once per explicit build or
finalization. No sleeping, background retries, or exponential-backoff mechanism
belongs in a one-invocation handle. Applications choose any subsequent retry
policy.

### 3.3. R3: Compose localizers without losing fallback provenance

Add reusable ordered composition over existing `Localizer` implementations in
`ortho_l10n`, preserving nominal type identity through the `ortho_config`
re-exports. The application declares layer order and source fallback. A
Netsuke-shaped composition tries the selected consumer catalogue, consumer
source-language catalogue, library defaults, then an explicit caller fallback.
Theoremc's proposed consumer/library/default-string chain exercises the same
mechanism with different resources.[^1][^5]

An earlier usable translation wins. Missing values and reported formatting
failures advance to the next layer; they remain distinguishable in diagnostics.
An English default embedded inside an earlier layer must not mask a later
consumer translation unintentionally. Document how builders disable or place
their internal defaults when joining a chain.

Preserve `LocalizationArgs` values and their numeric types across every layer.
Do not stringify arguments before forwarding them. Preserve existing isolation
settings and configure any explicit override before publishing a snapshot. RFC
0005 defines the plural and bidirectional acceptance cases.

`Localizer::lookup` returns only `Option<String>` today. It cannot distinguish
a missing message from a formatting failure, establish direct catalogue
coverage, or identify the supplying layer by itself. Preserve this compatible
trait surface and expose richer evidence through additive reports or a
companion capability. A third-party localizer that cannot provide such evidence
must report it as unavailable; successful rendering must not invent coverage.

### 3.4. R4: Report outcomes without owning application output

Distinguish locale normalization failure, unsupported preference, expected
regional fallback, catalogue build failure, missing value, formatting failure,
and successful fallback. Reports carry stable identifiers, known requested and
effective locales, and bounded source categories. Do not log arbitrary argument
values or label metrics with raw user input.

Core missing-translation reporting must work without the `i18n-embed` feature.
Keep runtime events free of Clap types; the `ortho_config` adapter attaches
`ErrorKind` or command-metadata context at its own boundary. Tooling may
aggregate those records for translators. Applications choose severity,
deduplication, buffering, and stderr or structured-output routing. Existing
tracing defaults remain compatible until an explicit migration changes them.

Netsuke buffers early warnings until it knows the output mode. Theoremc's CLI
separates human diagnostics from stable machine codes and exit behaviour. These
require injectable reporting, not unconditional library banners on stdout or
stderr.[^7][^8]

The optional `i18n-embed` bridge must preserve the same successful lookup,
argument, fallback, and snapshot contracts before claiming parity. In version
0.16.0, `has()` searches all loaded bundles, while rendering follows selected
language indices. Attribute-only messages lack a value, and the convenience
formatter can return partial output after logging formatting errors.
`select_languages` returns another loader but shares mutable bundle
configuration. An `Arc<FluentLanguageLoader>` alone proves none of direct
coverage, successful formatting, or immutable snapshots.[^9]

Resolve these capabilities against the pinned public API before stabilizing the
adapter. Freeze bundle mutation by an explicit host contract or construct
independent snapshot state. If the API cannot expose the required evidence,
defer that capability or seek an upstream API; do not claim parity through a
`has()` plus `get()` wrapper. Ordinary Fluent adoption proceeds independently.

## 4. Acceptance and roadmap traceability

| Requirement       | Required evidence                                                                                                                                                                                                                                     | Phase 11 work                      |
| ----------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------- |
| R1                | Injected precedence tables, strict/POSIX rejection cases, preserved full configured tag, explicit script/region fixtures, and catalogue-locale formatting.                                                                                            | 11.3.4 and 11.3.5                  |
| R2                | Help/version/parse-error outcomes perform no localization-induced config read or false drop warning; finalization changes only future rendering; simultaneous snapshots retain their own output; construction failure and recovery remain observable. | 11.3.2 and 11.3.3                  |
| R3                | Consumer hit, miss, format failure, source hit, default hit, and total miss; numeric arguments survive; each report identifies the actual supplier or explicitly unknown provenance.                                                                  | 11.3.4                             |
| R4                | Reporter works with the bridge disabled; machine output remains parseable during failures; runtime dependency checks retain ADR-0015; bridge tests exercise selected versus merely loaded catalogues and shared mutation.                             | 11.2.3, 11.4.1, 11.4.2, and 11.6.1 |
| Consumer adoption | Native Fluent migration examples for Netsuke and Weaver; an existing-loader example for Spycatcher; prospective podbot and theoremc fixtures with truthful implementation status.                                                                     | 11.7.2, 11.7.3, and 11.7.4         |

_Table 3: Observable requirements and delivery ownership._

## 5. Compatibility and migration

Preserve existing default resources, lookup signatures, identifier conventions,
and type re-exports. Keep environment policy opt-in. Introduce composition and
selection metadata additively; applications can adopt them without changing
their configuration types, diagnostic enums, or catalogue namespaces.

Migrate Netsuke and Weaver incrementally once the relevant runtime slice passes
its acceptance cases. Do not wait for the example's complete migration,
embedded field defaults, the optional bridge, or another consumer's rollout.
Retain Netsuke's global diagnostic adapter and application negotiation policy.
Remove its local chaining wrapper only after replacement preserves its fallback
order and improves locale reporting.

Spycatcher keeps its application-owned assets and library-error mapping. A
bridge can remove duplicate loading where both paths actually use the same
resources and selection; it cannot remove domain-specific diagnostic mapping or
promise identical startup and post-merge locale choices.

Reconcile implementation plans with this RFC before public API stabilization.
In particular, [PR #741](https://github.com/leynos/ortho-config/pull/741) is a
resolver plan at this review, not evidence that the lifecycle has shipped. No
deprecation or removal version follows from this proposal.

## 6. Alternatives and outstanding decisions

Copying Netsuke's helpers would carry its locale policy, process-global
adapter, and lost wrapper metadata into a general library. Requiring
`i18n-embed` would add an unnecessary loader to Weaver and native Fluent
consumers. A single bundle built under the requested locale would apply the
wrong formatting rules to fallback resources. Keep the existing ownership
boundary and compose explicitly selected snapshots instead.

Before implementing 11.3.2 and 11.3.4, settle the smallest additive shape for
selection metadata, per-lookup provenance, terminal completion, and a factory
that accepts an already selected localizer. Resolve those shapes with the
Netsuke and theoremc fixtures rather than adding a general diagnostic
framework. Before 11.4.1, prove which bridge capabilities the pinned dependency
exposes and document the host mutation obligations. These gates do not block
independent resolver or native Fluent work.

[^1]: Netsuke at `a9de892694f8fdcf73622b599128350d9efdb00d`:
    [locale resolution](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/src/locale/resolution.rs),
    [catalogue registry and policy](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/src/locale/catalogues.rs),
    and [localizer composition](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/src/cli/localization/mod.rs).

[^2]: Weaver at `d046c819f74ebd402df6102f9663285fe931ba5b`:
    [native localizer](https://github.com/leynos/weaver/blob/d046c819f74ebd402df6102f9663285fe931ba5b/crates/weaver-cli/src/localizer.rs)
    and [locale representation and round-trip tests](https://github.com/leynos/weaver/blob/d046c819f74ebd402df6102f9663285fe931ba5b/crates/weaver-config/src/locale.rs).

[^3]: Spycatcher harness at `454f091af04356dc5f5dbe32b3dd4adc51dba4de`:
    [CLI localizer](https://github.com/leynos/spycatcher-harness/blob/454f091af04356dc5f5dbe32b3dd4adc51dba4de/src/cli/localizer.rs),
    [runtime initialization](https://github.com/leynos/spycatcher-harness/blob/454f091af04356dc5f5dbe32b3dd4adc51dba4de/src/bin/spycatcher_harness/startup_localization.rs),
    and [library rendering](https://github.com/leynos/spycatcher-harness/blob/454f091af04356dc5f5dbe32b3dd4adc51dba4de/src/i18n.rs).

[^4]: podbot at `a9b7f93012b2258e0ce280d71f4e01d43f011d4c`:
    [CLI](https://github.com/leynos/podbot/blob/a9b7f93012b2258e0ce280d71f4e01d43f011d4c/src/cli/mod.rs),
    [configuration model](https://github.com/leynos/podbot/blob/a9b7f93012b2258e0ce280d71f4e01d43f011d4c/src/config/types.rs),
    and [public feature boundary](https://github.com/leynos/podbot/blob/a9b7f93012b2258e0ce280d71f4e01d43f011d4c/tests/cli_feature_gating.rs).

[^5]: theoremc at `cd2cffa13614555bb2aaf369a0714782b3e9d256`:
    [current CLI](https://github.com/leynos/theoremc/blob/cd2cffa13614555bb2aaf369a0714782b3e9d256/crates/cargo-theorem/src/cli.rs),
    [proposed ADR-0002](https://github.com/leynos/theoremc/blob/cd2cffa13614555bb2aaf369a0714782b3e9d256/docs/adrs/adr-0002-library-first-internationalization-and-localization-with-fluent.md),
    and [localization roadmap](https://github.com/leynos/theoremc/blob/cd2cffa13614555bb2aaf369a0714782b3e9d256/docs/roadmap.md#8-library-first-localization-with-deterministic-machine-output).

[^6]: [ADR-0015](../adrs/adr-0015-localization-runtime-boundary.md) and
    [runtime source](https://github.com/leynos/ortho-config/blob/6b43594120e48dafc2f8dc7e516ea154923b6ba2/ortho_l10n/src/lib.rs).

[^7]: Netsuke's
    [terminal startup paths](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/src/main_startup/mod.rs),
    [runtime initialization and warning routing](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/src/main.rs),
    and [application-owned localizer](https://github.com/leynos/netsuke/blob/a9de892694f8fdcf73622b599128350d9efdb00d/src/localization/mod.rs).

[^8]: theoremc's
    [CLI diagnostics](https://github.com/leynos/theoremc/blob/cd2cffa13614555bb2aaf369a0714782b3e9d256/crates/cargo-theorem/src/cli_diagnostics.rs)
    and [human and machine output contract](https://github.com/leynos/theoremc/blob/cd2cffa13614555bb2aaf369a0714782b3e9d256/docs/cargo-theorem-cli-design.md#82-human-and-machine-output).

[^9]: [`i18n-embed` 0.16.0 source](https://docs.rs/i18n-embed/0.16.0/src/i18n_embed/fluent.rs.html):
    `get_args_fluent`, `has`, `select_languages`, `with_bundles_mut`, and
    `load_languages`.
