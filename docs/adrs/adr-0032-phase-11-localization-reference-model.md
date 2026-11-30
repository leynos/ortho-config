# Architectural decision record (ADR) 0032: Phase 11 localization reference model

## Status

Proposed. This record applies the accepted ADR-0015 ownership boundary to the
new Phase 11 requirements; it does not supersede that decision or declare the
proposed APIs implemented.

## Date

2026-11-30.

## Context and problem statement

Phase 11 originally promoted helpers from the `hello_world` example. Netsuke
now supplies broader evidence: 35 catalogues, regional and script negotiation,
startup and merged snapshots, typed plural arguments, right-to-left fixtures,
catalogue audits, and release-help metadata composition. Weaver, Spycatcher
harness, podbot, and theoremc expose additional ownership and compatibility
constraints. The immutable evidence and implementation/proposal distinctions
live in [RFC 0004](../rfcs/rfc-0004-localization-lifecycle-and-composition.md)
§2 and [RFC 0005](../rfcs/rfc-0005-localization-catalogue-and-cli-contracts.md)
§2.

Copying Netsuke wholesale would also copy application policy and known gaps.
Its global diagnostic localizer, regional preferences, catalogue prose, and
configuration selectors have no universal meaning. Its subset catalogue audit
and wrapper metadata loss are reasons to improve the shared contract.

## Decision drivers

- Replace repeated mechanics while preserving each consumer's public tokens,
  identifiers, interpolation arguments, and configuration ownership.
- Keep ordinary Fluent adoption independent of optional loader integration.
- Preserve ADR-0015's reusable runtime and nominal type identity.
- Separate runtime fallback success from evidence of translation completeness.
- State observable contracts before choosing public APIs that dependencies
  cannot implement.

## Proposed direction

Adopt Netsuke as the reference model for Phase 11 requirements, with the other
four consumers as compatibility and prospective-adoption cases. Assign the
mechanics to the existing owners:

| Owner                        | Responsibility                                                                                                                                                            |
| ---------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ortho_l10n`                 | Lookup, typed Fluent arguments, catalogue composition, shared identifier normalization, and backend-level outcome reporting. No configuration or Clap dependencies.       |
| `ortho_config`               | Clap command/error adaptation, configuration integration, and application-facing locale/lifecycle conveniences. Environment discovery remains explicit and injectable.    |
| `cargo-orthohelp`            | Mounted inventory, declaration provenance, direct-catalogue audit, and translator reports.                                                                                |
| Application/library consumer | Product resources and vocabulary, full configured locale identity, negotiation/fallback policy, diagnostic mapping, globals, output routing, and configuration discovery. |

_Table 1: Ownership of the proposed Phase 11 work._

Keep the existing `Localizer` contract compatible. Add provenance without
pretending `Option<String>` proves catalogue coverage. Completion of a boot
handle includes normal terminal startup outcomes; snapshot clones remain valid
after finalization. Applications own any long-lived swap mechanism.

Require the optional `i18n-embed` adapter to demonstrate selected-language
lookup, formatting failure, argument, and snapshot semantics before claiming
parity. Its delivery must not gate native Fluent composition, reporting, or
Netsuke/Weaver migration. Resolve Clap's rich-error strategy against its actual
public API rather than the unsupported custom-context substitution sketch.

## Alternatives considered

- **Keep example promotion as the sole reference.** This omits independent
  parser models, existing custom namespaces, catalogue negotiation, and strict
  audit requirements demonstrated by consumers.
- **Copy Netsuke's complete localization stack.** This transfers application
  policy and existing weaknesses into the runtime.
- **Standardize on one application loader.** This imposes a new dependency and
  lifecycle on native Fluent consumers and prospective library users.

## Consequences and acceptance

The roadmap retains existing task identifiers and completion history, adds
missing work, and removes false dependencies on optional features. RFC 0004 §4
and RFC 0005 §4 map each requirement to observable acceptance evidence and its
owning task. Runtime changes, dependency additions, downstream migrations, and
release commitments require subsequent implementation work.

Before acceptance, review the proposed ownership table and the additive
selection/reporting, custom-metadata, and error-adapter decision gates.
Preserve ADR-0006's identifier convention and ADR-0011's opt-in declaration
artefacts. No accepted decision changes implicitly through this proposal.

## References

- [ADR-0015: Reusable localization runtime](adr-0015-localization-runtime-boundary.md).
- [CLI localization design](../cli-localization-design.md).
- [Phase 11 roadmap](../roadmap.md#11-promote-and-widen-the-cli-localization-surface).
