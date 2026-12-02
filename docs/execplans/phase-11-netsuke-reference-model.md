# Align Phase 11 with Netsuke's localization reference model

This execution plan records a documentation change. The technical-design,
roadmap, and df12-copy skills inform the review and writing workflow.

Status: COMPLETE for documentation and validation. Publication details belong
in the pull request that carries this change.

## Purpose and outcome

Make Phase 11 implementable against current consumer evidence. Add proposed
RFCs for runtime/lifecycle and catalogue/CLI contracts, record the ownership
decision, reconcile the design documents, and update the roadmap without
claiming implementation completion. The requested deliverable is a pull request
against `leynos/ortho-config`.

## Context and prerequisites

The rebased candidate is `e2be1e9b99c61d8e9f50001b5886ca30e4f902b0`. Start from
`docs/contents.md`, `docs/cli-localization-design.md`, `docs/design.md` §4.12,
and `docs/roadmap.md` Phase 11. ADR-0006, ADR-0011, and ADR-0015 govern
identifier compatibility, opt-in artefact emission, and the localization
runtime boundary. Current consumer evidence appears as immutable source links
in RFC 0004 and RFC 0005.

## Constraints

- Change documentation only. Preserve current public APIs, dependency
  manifests, runtime behaviour, and completed execution-plan history.
- Keep existing roadmap identifiers and check states. Add explicit tasks for
  missing requirements rather than silently extending completed tasks.
- Leave roadmap tasks with an open pull request unchanged, and carry their new
  requirements in follow-up tasks instead.
- Mark the RFCs and ownership ADR proposed. Distinguish shipped code,
  workarounds, future consumer requirements, and new upstream proposals.
- Preserve application ownership of policy, resources, diagnostics, globals,
  and output routing. Keep optional bridge work off native Fluent adoption's
  dependency path.
- Follow `AGENTS.md` and `docs/documentation-style-guide.md`, including
  Oxford spelling, stable links, table captions, and numeric footnotes.

## Milestones and acceptance

1. Pin consumer evidence and compare it with target source and accepted ADRs.
   Success: all five named consumers contribute supported requirements, with
   current and prospective behaviour clearly labelled.
2. Draft RFC 0004, RFC 0005, and proposed ADR-0032; reconcile the two design
   documents and Phase 11. Success: every new requirement names an owning task
   and observable acceptance evidence; optional features introduce no false
   dependencies.
3. Review terminology, compatibility, snapshot and reporting guarantees,
   catalogue audit semantics, citations, and roadmap dependencies. Success:
   independent review finds no unresolved contradiction or unsupported claim.
4. Validate documentation and inspect the complete diff. Use `make fmt`,
   `make check-fmt`, `make markdownlint`, and `make nixie` where their tools
   are available; record actual component checks and any unavailable gates in
   the pull request. Check local links, anchors, task-reference validity,
   dependency cycles, preserved check states, and whitespace.
5. Commit the focused documentation change and open the requested pull
   request. Keep validation output and transient run details in the PR rather
   than the long-lived design documents.

## Risks and tolerances

The main risks are treating a fallback hit as a translation, importing
application policy, overstating typestate or loader immutability, and promising
Clap APIs that do not exist. Resolve those in the requirements before selecting
an implementation. A required runtime change or an amendment to an accepted ADR
falls outside this documentation increment; name it as subsequent work instead.

## Progress

- [x] Inspect the target baseline and pin all five consumer snapshots.
- [x] Verify current `i18n-embed` and Clap limitations against primary source.
- [x] Draft the companion RFCs and proposed ownership ADR.
- [x] Reconcile design, roadmap, and documentation index.
- [x] Complete independent review and documentation validation.
- [x] Prepare the reviewed change for pull-request publication.
- [x] Rebase onto the live target, renumber the proposed ADR, and restore the
  two roadmap tasks that already have open pull requests, adding follow-ups for
  their expanded requirements.

## Surprises and discoveries

- Theoremc and Spycatcher already call promoted parser helpers; the original
  evidence section treated all consumers as pre-promotion.
- Weaver preserves locale extensions that `LanguageIdentifier` alone cannot
  represent. Keep configuration identity distinct from catalogue selection.
- A boot `&Arc` permits cloning, and an `i18n-embed` selected loader can share
  mutable bundle state. Neither establishes snapshot isolation on its own.
- Clap's rich formatter does not read the proposed custom context slot.
- Netsuke's audit is a useful reference but deliberately parses only a Fluent
  subset; the upstream audit needs complete syntax and collision checks.
- The target branch claimed ADR-0028 through ADR-0030 while this work was in
  review, so the proposed ownership record was renumbered to ADR-0031. A later
  target commit then claimed ADR-0031 for the release helper, so the proposed
  record is renumbered again to ADR-0032.
- Roadmap tasks 11.2.1 and 11.3.1 already have open pull requests. Their task
  text is restored to the target version, and the expanded requirements move to
  follow-up tasks 11.2.5 and 11.3.5.

## Decision log

- Split the proposal into runtime/lifecycle and catalogue/CLI RFCs so each
  owns a coherent set of contracts and acceptance criteria.
- Keep ADR-0015 accepted and unchanged; add a proposed record applying its
  boundary to the wider Phase 11 requirements.
- Preserve completed roadmap work and remove only unsupported future
  implementation assumptions and optional-feature dependencies.

## Outcomes and retrospective

The change adds two proposed RFCs and one proposed ownership ADR (ADR-0032),
reconciles the CLI and core designs, updates Phase 11, and indexes the new
documents. All 103 existing roadmap task identifiers and completion states
remain unchanged; six tasks are added for the expanded requirements.
Independent review resolved the unsupported formatter sketch, stale shipped
claims, and ambiguity about references across separate Fluent bundles.

Markdown formatting, lint, spelling, diagram, link, footnote, and
task-reference checks pass. The pull request records tool versions and the
unavailable Rust gates. This documentation change does not deliver the proposed
Phase 11 runtime capabilities or change dependency manifests.
