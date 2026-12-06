# Architectural decision record (ADR) 0035: Global option glossary lint scope

## Status

Accepted.

Date: 2026-11-30.

## Context and problem statement

`docs/agent-native-cli-design.md` §5 fixes one canonical long option for each
human-facing presentation concept: `--color auto|always|never`,
`--emoji auto|always|never`, `--progress auto|always|never`,
`--accessibility auto|on|off`, `--plain`, `--no-pager`, `--width <columns>`,
`--locale <locale>`, `--quiet`, and `--verbose`. It also names the
improvisations that mean the same thing — `--output-format`, `--colour-policy`,
`--diag-json`, `--no-emoji`, boolean `--progress`, boolean `--accessible` — and
requires a project to be able to omit a concept it does not support.

The glossary has existed as data since roadmap item 6.3.2
(`cargo_orthohelp::policy::vocabulary::global_options`), but only the
skill-manifest validator read it. Nothing checked the CLI's own declared
options, so a project could ship `--no-emoji` and hear nothing.

The obstacle is that agent context has no global-option marker, and the derive
never emits clap's `global = true` for a user field. A rule that judged every
option whose name resembles a glossary entry would flag
`translate --language fr`, `export --columns a,b`, and `paint --colour red` —
correct domain options on correct domain commands. Design §3.4.1 states the
principle for skill validation: global-option policy applies only to options
stated to be global, "never to an option whose name merely resembles one"; the
developers' guide says classification "is supplied, never inferred". Design
§8.1 forbids inferring semantics from names or from absent data.

## Decision drivers

- Report a legacy or improvised spelling of a glossary concept when the CLI
  declares one, without being told which options are global.
- Never report a missing concept: omission is the documented escape hatch.
- Never claim an option is global on the strength of its name.
- Keep the glossary as the single owner of spellings, accepted values, and
  usage text, so this lint and the skill validator cannot disagree.
- Keep exception matching and the diagnostic type shared with the sibling rule
  groups, so a project that configures one exception sees one behaviour.
- Keep the report schema at version 1 and add no agent-context field.

## Options considered

### Option A: Judge every glossary spelling everywhere

Rejected. It reports domain options on domain commands, which the users' guide
promises it will not do, and the noise would push projects to switch the policy
off.

### Option B: Judge the root command only

Rejected. It misses nested `--no-emoji` and nested boolean `--progress`, which
are exactly the spellings §5 names.

### Option C: Ask the caller for a global-option list

Rejected for this rule group. The rule reads a compiled agent context, which
carries no such list, and roadmap 7.2.8's composition point has no such input.
Adding one would make the rule's verdict depend on data no producer supplies
today.

### Option D: Add a `global` marker to the agent-context schema

Rejected. The context is written by the derive, which does not know which
fields an application treats as global; the marker would have to be authored by
hand or inferred from the same name the rule is trying to stop inference from.
It would also change the schema.

### Option E: Placement and declared evidence (accepted)

On the root command every near-miss spelling is reported. On a nested command a
spelling is reported only when the declaration itself is evidence for the
concept: it declares enumerated values containing every identifying value of
the concept, or it is boolean for a concept with no free value and its spelling
is compound (contains `-`) or is `accessible`, which §5 names. A
structured-output spelling declared with enumerated values that exclude `json`
is silent because the declaration rules the concept out; a boolean declaration
is not counter-evidence, whatever values it records.

| Topic                       | A: everywhere | B: root only | C: caller list   | D: schema marker | E: placement |
| --------------------------- | ------------- | ------------ | ---------------- | ---------------- | ------------ |
| Catches nested `--no-emoji` | Yes           | No           | Only if supplied | Only if authored | Yes          |
| Leaves `paint --colour red` | No            | Yes          | Yes              | Yes              | Yes          |
| Needs data nobody supplies  | No            | No           | Yes              | Yes              | No           |
| Schema version 1 unchanged  | Yes           | Yes          | Yes              | No               | Yes          |
| Verdict is a declared fact  | Yes           | Yes          | Yes              | Partly           | Yes          |

_Table 1: Comparison of ways to scope the glossary lint._

## Decision outcome / proposed direction

The rule group is
`cargo_orthohelp::policy::rules::global_options::check_global_options(context,
mode) -> PolicyReport`.
It reports two rules:

- `agent-native.global-options.near-miss` / `global_option_near_miss` for a
  declared near-miss spelling.
- `agent-native.global-options.value` / `global_option_value` for a concept
  with a closed policy declared as a plain boolean. Boolean `--progress` is
  reported on every command, because §5 lists it as a near miss; boolean
  `--color`, `--emoji`, and `--accessibility` only on the root, so a domain
  command's own `--color` is left alone.

Every finding's `replacement` is the canonical usage — its first
whitespace-delimited token is the canonical spelling — so a consumer can act on
it without parsing the message. Messages follow three fixed templates and never
echo a declared value.

**The table stays the single owner.** `GlobalOptionConcept` gains a
`placeholder` field so `--width <columns>` and `--locale <locale>` render as §5
writes them, becomes `#[non_exhaustive]`, and corrects its `accepted_values`
comment: an empty list means "a switch or a free value", not "a boolean".
Spellings do not change. Lint _scoping_ lives in the rule module, not in the
table, so the skill validator's behaviour cannot change by accident.

**Exceptions.** A `flag` exception with the same name and an absent or equal
`command_path` suppresses a finding. `ExceptionScope` is the only matcher for
this group and the skill validator alike. `PolicyResult` is the only diagnostic
type for this group; the skill validator keeps its `ValidationFinding` type.

**What is not checked.** Declared value sets are not compared with the
glossary: §5 says accepted values match exactly, but the derive records the
author's casing, so a comparison would either disagree with the skill validator
or contradict §5. The shape of switches and free values is not checked. An
option that never reaches agent context — one added to clap by hand — is
invisible. Short-only options, clap aliases, and `hide_in_help` fields go
unreported; hiding a legacy option for one release is the intended migration
path.

### Formal verification

No obligation here meets the repository's three-part criterion for Verus: an
unbounded domain, no finite quotient that enumeration exhausts, and a proof
that adds evidence about shipped code beyond a library law. The table is a
compile-time constant, so well-formedness is decided by iteration. The
classifier depends only on a name, a place, and a declared form, and `verdict`
reads declared values only through set membership against a six-value
vocabulary, so an exhaustive enumeration over 35 names, two places, and 129
declarations covers it: 9,030 cases. The remaining obligations — omission
monotonicity, locality of appended commands, order, exception monotonicity, and
no-echo — are filter and map laws over the report model, tested as properties
against committed mutant checkers.

The decision reopens if a rule relates two inputs or two commands (for example
"flag `--no-color` only when `--color` is absent"), if name matching stops
being equality, or if the verdict acquires numeric or ordering logic.

## Goals and non-goals

- Goals:
  - Report declared near misses and boolean policy options.
  - Leave unsupported, domain, and undeclared concepts silent.
  - Share the table, the exception matcher, and the diagnostic type.
  - Keep schema version 1 and add no agent-context field.
- Non-goals:
  - Compare declared value sets with the glossary.
  - Check switch or free-value shape.
  - Supply a global-option classification the context does not carry.
  - Wire the group into `--check-agent-native`, which stays
    configuration-only and bridge-free.

## Migration plan

- `PolicyResult` gains a `replacement` field and becomes `#[non_exhaustive]`.
  Construction as a struct literal is no longer available outside the crate; use
  `PolicyResult::new` with `with_replacement` and `with_location`. The change
  is recorded in the v0.13.0 migration guide.
- The width and locale usage text gains its placeholder, which changes the
  skill validator's message for a global `--columns`, `--terminal-width`,
  `--lang`, or `--language`. No finding appears or disappears.
- The report schema version, the agent-context and documentation schemas, the
  policy configuration grammar, the glossary's spellings, and every golden
  snapshot are unchanged. `replacement` is omitted from the wire when absent,
  so existing reports serialize identically.
- Roadmap 7.2.8 owns composing rule groups into `cargo orthohelp check` and any
  per-group coverage counts. A clean report from this group means no _declared_
  near miss; it is not proof of conformance.

## Known risks and limitations

- A context rooted at a wrapper command, such as a Cargo-style `cargo demo`,
  gives every real option a two-segment path, so root-only checks see nothing.
  The documented root type is the options struct, not the wrapper.
- A nested, non-boolean near miss without declared values, and a nested
  single-word boolean other than `--accessible`, are silent by design.
- Following two pieces of advice can produce two options for one concept
  (`--diag-json` and `--output-format` both become `--json`). Convergence is
  claimed per option, not per CLI.
- A single-command CLI carries domain options on its root, so a root spelling
  such as `cut --columns` is reported. The exception recipe covers it.

## Architectural rationale

The rule reads only what the context declares, so its verdict is a fact about
the declaration rather than an inference about the program. Scoping by
placement and declared evidence keeps that property while recovering the cases
§5 names, and putting the scoping in the rule module rather than the table
keeps the skill validator's separately justified classification untouched.
Sharing the exception matcher and the diagnostic type is the narrowest possible
sharing: the two consumers must agree about what an exception covers and about
what a finding is, and nothing else.

## References

- [Roadmap item 7.1.3](../roadmap.md).
- [Agent-native CLI design](../agent-native-cli-design.md) §3.4.1, §5, §8.1.
- [Users' guide: Lint global option names](../users-guide.md#lint-global-option-names).
- [ExecPlan: 7.1.3 canonical human-facing global option glossary](../execplans/7-1-3-canonical-human-facing-global-option-glossary.md).
- [ADR-0008: Agent-native policy configuration](adr-0008-agent-native-policy-configuration.md).
- [ADR-0016: Dual renderer metadata surface](adr-0016-dual-renderer-metadata-surface.md).
