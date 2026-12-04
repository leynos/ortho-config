# 11.3.1 Add the `LocaleResolver` trait and shipped implementations

This ExecPlan (execution plan) is a living document. The sections `Constraints`,
`Tolerances`, `Risks`, `Progress`, `Surprises & discoveries`, `Decision log`,
`Outcomes & retrospective`, `Conformance basis`, and `Verification plan` must
be kept up to date as work proceeds.

Status: COMPLETE (implemented and validated; restacked onto `main` after
[#588](https://github.com/leynos/ortho-config/pull/588) merged)

Branch: `11-3-1-locale-resolver-trait-and-shipped-implementations`

Roadmap item: 11.3.1 in `docs/roadmap.md`.

## Purpose / big picture

OrthoConfig is a Rust library that merges command-line, environment, and file
configuration. It also translates command-line help and parse errors. To
translate anything, an application must first choose a *locale*: a language tag
such as `ja-JP`. The choice is awkward because a user may name the locale with
a flag, yet an error in parsing that flag must already be translated. There are
therefore two moments: the *boot* locale, chosen before any flag is read, and
the *merged* locale, chosen after configuration has been merged.

Today the crate offers nothing for either moment. The `hello_world` example
holds the only implementation in this repository, and consumers write their
own. Netsuke, a downstream build tool, has a separate normalizer; Weaver and
Spycatcher-harness each have different rules.

After this change an application can write:

```rust
use ortho_config::{EnvLocaleResolver, LocaleResolver, MapEnv};
use std::sync::Arc;

let env = Arc::new(MapEnv::new().with_var("LANG", "ja_JP.UTF-8"));
let resolver = EnvLocaleResolver::new(env);
assert_eq!(resolver.boot_locale().to_string(), "ja-JP");
assert_eq!(resolver.merged_locale(Some("en-GB")).to_string(), "en-GB");
assert_eq!(resolver.merged_locale(None).to_string(), "ja-JP");
```

The change adds one trait, `LocaleResolver`, and three implementations:
`EnvLocaleResolver` (POSIX environment variables), `FixedLocaleResolver` (one
constant boot locale), and `ConfigLocaleResolver` (a primary resolver plus a
locale read from merged configuration). Nothing in the crate uses them unless
an application constructs one, so existing applications behave exactly as
before. The `hello_world` example starts using `EnvLocaleResolver`, which
deliberately changes its behaviour for the inputs listed under D4.

This plan does not build a localizer from the chosen locale. That is
`BootLocalizer`, roadmap item 11.3.2.

## Approval requested

Approved on 2026-11-30. Items A1 to A9 are accepted as written. Item A10 is
accepted for its export shape; its open sub-choice (wait for #588 or stack on
its head) is resolved by D19 in favour of stacking. Each item names the
decision that explains it.

- A1 (D1). The new types live in `ortho_config`, not in `ortho_l10n`.
- A2 (D4). `EnvLocaleResolver` corrects the example's POSIX rules rather than
  mirroring them "exactly", as design §5.1 asks. D4 tabulates every change.
- A3 (D5). An environment value that names no locale is skipped, and the next
  variable is consulted.
- A4 (D6). An explicit override is trimmed, which design §5.1 does not do, and
  one that does not parse is treated as no override. It is reported by a `warn`
  event that omits the value. This is a deliberate waiver of the preference for
  quiet library calls.
- A5 (D7). `ConfigLocaleResolver` takes an already-parsed locale and applies the
  order explicit, then configured, then primary. The review found that a
  command-line application which passes its merged value to `merged_locale`
  does not need this type. The plan keeps it, because the roadmap names it, and
  corrects the design's description of its purpose.
- A6 (D8). `FixedLocaleResolver` fixes the boot locale only. A valid explicit
  override still wins.
- A7 (D13). Tags are validated more strictly than `unic-langid` does, so a few
  malformed overrides that design §5.1 would accept are rejected.
- A8 (D10). The example's `detect_locale` is replaced now rather than in 11.7.1.
- A9 (D11). A new Architectural Decision Record (ADR) records the decisions, and
  the developers' guide gains a third permitted reader of `EnvSource`.
- A10 (D16, D17). The new types follow the export shape of open PR #588:
  reachable at the crate root and through the public `ortho_config::localizer`
  module, with a test for both paths. Implementation starts from a `main` that
  contains #588. If #588 is still open when this plan is approved, stop and ask
  whether to wait for it or to stack this branch on its head.

## Constraints

- Implementation begins only after explicit approval of this plan.
- The trait keeps the shape in design §5.1: `LocaleResolver: Send + Sync`,
  `boot_locale(&self) -> LanguageIdentifier`, and a provided
  `merged_locale(&self, explicit: Option<&str>) -> LanguageIdentifier`. It must
  remain usable as `Arc<dyn LocaleResolver>`, because 11.3.2 holds it that way.
  It is not sealed, because applications are entitled to their own resolvers.
- Environment detection is opt-in. No existing function, default, derive, or
  builder may construct an `EnvLocaleResolver`, and it must not implement
  `Default` (design §1.1; roadmap 11.3.1).
- All environment access goes through `ortho_config::EnvSource`, by exact
  variable name. No new call to `std::env` is permitted in `ortho_config`, and
  no enumeration (RFC 0001). `ProcessEnv::get` stays the crate's only
  `std::env::var_os` call.
- `ortho_l10n` must not change. ADR-0015 forbids it from depending on
  `ortho_config` and leaves requested-locale policy outside it.
- `merged_locale` and `boot_locale` must not panic for any input, including
  values that are not Unicode.
- Events must not contain environment values or override text. Every field is a
  member of a closed `&'static str` vocabulary, as in
  `ortho_config/src/merge_telemetry.rs`. No `#[tracing::instrument]` attribute
  may be used on these methods, because it records arguments by default.
- No new dependency, Cargo feature, or manifest change. `googletest`,
  `pretty_assertions`, `rstest`, `rstest-bdd`, `proptest`, and `trybuild` are
  already development dependencies of `ortho_config`.
- Minimum supported Rust version stays 1.89. `unsafe` is not used.
- Every file stays at or below 400 lines. Workspace lints deny
  `missing_docs_in_private_items`, `missing_const_for_fn`, `must_use_candidate`,
  `expect_used`, `indexing_slicing`, `string_slice`, `shadow_reuse`, and
  `self_named_module_files`, among others; use `mod.rs` directories. Whitaker
  holds cognitive complexity at 9.
- Tests do not change the process environment. Only a child process started
  through `assert_cmd` may have its environment set.
- Completed ExecPlans and accepted ADR text are history and are not edited.
- The API is pre-1.0 and new. No compatibility layer is permitted.

## Tolerances (exception triggers)

The comparison base is the merge base with `origin/main` when implementation
starts. Count net lines (additions minus deletions) from
`git diff --numstat "$(git merge-base HEAD origin/main)"`, excluding
`docs/execplans/**`. Classify whole files. Each limit applies independently.

- Production code: `ortho_config/src/**` except files whose names end in
  `tests.rs`, counted on its own. Limit: 500 net lines. Estimate 360, of which
  about half is required Rustdoc. `examples/hello_world/src/**` is counted
  separately and must not grow.
- Test code: `ortho_config/tests/**`, `ortho_config/src/**/*tests.rs`, and
  `examples/hello_world/tests/**`. Limit: 1,400 net lines. Estimate 1,050.
- Configuration: `Cargo.toml`, `Cargo.lock`, `.config/**`, `.github/**`,
  `Makefile`, `typos*.toml`. Limit: 10 net lines. Estimate 0.
- Documentation: `docs/**` except ExecPlans, `CHANGELOG.md`, and READMEs. Limit:
  550 net lines. Estimate 430.
- Files: 40 non-ExecPlan files. Estimate 32.
- Interface: any public item or public path beyond those in "Interfaces and
  dependencies".
- Dependencies: any.
- Architecture: any change to `ortho_l10n`, `Localizer`, `EnvSource`, or derive
  output.
- Iterations: a gate that still fails after three distinct repairs.
- Time: a milestone that takes more than eight working hours, excluding time
  spent waiting for the shared compiler queue.
- Ambiguity: a reading of design §5 that changes an observable result.

When a limit is reached, stop, record options in `Decision log`, and ask.

## Risks

- Risk: #588 (11.2.1) changes again, or merges in a different shape, before
  `EP-M1`. It edits every shared file this plan touches: the two re-export
  lists, the BDD step and scenario registries, the three documentation-example
  registries, `CHANGELOG.md`, the v0.12.0 migration guide, both guides, design
  §6, and `examples/hello_world/src/localizer.rs`. Severity: low. Likelihood:
  medium. Mitigation: D17 sequences this work after #588, and D18 places every
  shared edit away from #588's hunks. Before `EP-M1`, re-run the comparison
  recorded under "Coordination with #588"; a change to the export shape is a
  deviation to record in D16, not a local fix.
- Risk: the ADR number collides. `main` now holds ADR-0026 to ADR-0028, and
  #588 also adds an ADR-0028, which it must renumber before it merges.
  Severity: low. Likelihood: high. Mitigation: allocate the next number free on
  `origin/main` in `EP-M4`, after #588 has merged, and re-check before merge.
  This plan calls it "the locale-resolution ADR".
- Risk: an image exports `LC_ALL=C.UTF-8`, and a user who set only `LANG` gets
  English and reports a defect. Severity: low. Likelihood: medium. Mitigation:
  POSIX and gettext require it; the guide explains it; and the `debug` event in
  D14 names the variable that decided.
- Risk: a word that is not a language shadows a later variable. `unic-langid`
  accepts any 2, 3, or 5 to 8 letters, so `LANG=japanese`, `LC_ALL=unset`, and
  `LC_ALL=und` are all usable. Severity: low. Likelihood: low. Mitigation:
  documented and pinned by named cases. A list of real languages is out of
  scope.
- Risk: a `@modifier` carries meaning that is lost; `sr_RS@latin` becomes
  `sr-RS` and `ca_ES@valencia` becomes `ca-ES`. Severity: medium for those
  users. Likelihood: low. Mitigation: documented limitation; the example
  rejects these values entirely today. See D4.
- Risk: the compiler queue on the shared host makes gates slow. Severity: low.
  Likelihood: high. Mitigation: queued builds are normal; do not restart them.

## Progress

- [x] (2026-11-24 20:05Z) Four read-only Wyvern surveys: code, tests,
  documentation history, and the `unic-langid` parser with downstream consumers.
- [x] (2026-11-24 20:20Z) Prior-art research and initial draft (`7db7a394`).
- [x] (2026-11-24 20:50Z) Three-seat community-of-experts review applied.
- [x] (2026-11-30) Shared localizer and public export edits aligned with open
  #588 at `7b3da836` (D16 to D18).
- [x] (2026-11-30) Plan approved by the user, with A1 to A9 accepted as
  written and A10 resolved by D19.
- [x] (2026-12-01) `EP-M1` trait, `FixedLocaleResolver`, and
  `ConfigLocaleResolver` implemented and validated. Focused evidence: 27
  integration tests, the trybuild pass fixture, three behavioural scenarios,
  and eight doctests pass; four negative controls each failed the named tests
  before being reverted (`Artefacts and notes`).
- [x] (2026-12-01) `EP-M2` `EnvLocaleResolver` and POSIX interpretation
  implemented and validated. Focused evidence: 26 library tests, 37 integration
  tests, six behavioural scenarios, and 11 doctests pass; ten negative controls
  each failed the named tests (`Artefacts and notes`).
- [x] (2026-12-01) `EP-M3` the example's end-to-end route implemented and
  validated: the three new precedence cases failed before the change and pass
  after it, all 22 `localised_help` tests pass, and every existing snapshot is
  unchanged.
- [x] (2026-12-01) `EP-M4` ADR-0031, both guides, the design document, the
  migration guide, the changelog, the contents index, and the roadmap are
  updated; the documentation-example suite compiles and runs the new guide
  program, and the end-to-end acceptance commands produce the promised copy.

## Surprises & discoveries

- Observation: the example accepts `POSIX.UTF-8` as a language named `posix`.
  Evidence: `parse_posix_locale` compares the whole value with `POSIX` before
  it strips the codeset, and `unic-langid` accepts any 5 to 8 letter language.
  Impact: that locale has no catalogue, so the user loses the English copy. D4.
- Observation: the example rejects `C.UTF-8`, the usual container locale, and
  falls through. With `LC_ALL=C.UTF-8` and `LANG=ja_JP.UTF-8` it selects
  Japanese. GNU gettext says `C.UTF-8` "disables all localization as well".
  Impact: D4.
- Observation: `unic-langid` 0.9.6 does not validate a four-byte variant that
  begins with a digit, and never checks the first byte of any four-byte
  variant. Evidence: `Variant::from_bytes` in `src/subtags/variant.rs`. The
  strings `en-1.ab`, `en-@abc`, and `en-1` followed by an escape sequence all
  parse, and `en-zzzzz-abcd` displays as `en-abcd-zzzzz`, which reads back with
  a script. Impact: the first draft's parser axiom was false. D13.
- Observation: trimming only before the suffix is removed breaks the rule that a
  suffix never matters: `ja_JP .UTF-8` leaves a trailing space. Impact: D4
  trims twice.
- Observation: the review's corrections were checked at planning time by a
  throwaway Rust program, since deleted, that ran both algorithms against
  `unic-langid` 0.9.6 over 37,449 strings (all sequences of up to five tokens
  from `C`, `POSIX`, `aa`, `1`, `_`, `.`, `@`, and a space). INV-base,
  INV-portable, INV-extension, and INV-clean had no violations. The example
  accepted 2,740 strings, D4 newly accepted 4,236, and 3,078 were portable. The
  review's model found 754 violations of the first draft's INV-base and 12 of
  its INV-extension over the same strings, so the domain can expose the faults.
  This is planning evidence, not a substitute for the tests.
- Observation: the developers' guide names exactly two production readers of
  `EnvSource` and says that adding one "requires a decision about scope, not a
  call site". Impact: D3 and the locale-resolution ADR.
- Observation: #588 makes `localizer` a public module (`pub mod localizer` in
  `ortho_config/src/lib.rs`), adds the private `clap_error_ids` module with a
  `pub use` in `localizer/mod.rs`, and tests that its new items are exported
  through both the crate root and `ortho_config::localizer`
  (`matrix_is_exported_through_both_public_paths` in
  `ortho_config/tests/clap_error_matrix.rs`). Evidence: `git diff` between
  `6b435941` (its merge base) and `7b3da836`. Impact: D16.
- Observation: since the first draft, `main` has gained ADR-0026 to ADR-0028
  and `docs/v0-12-0-migration-guide.md`. ADR-0027 (agent-context summary locale
  selection) chooses a `cargo-orthohelp` catalogue at build time. It skips an
  unparsable locale and reports it, which is precedent for D5; it does not
  govern runtime resolution. Impact: the ADR risk, and `EP-M4` now adds an
  optional entry to the existing migration guide.
- Observation: #588's coverage gate parses the resolved `clap_builder` source,
  not `ortho_config`'s, so it constrains no module shape in this plan.
  Evidence: ADR-0028 in #588, "Decision", steps 5 and 6.
- Observation: the requested reference `docs/rtest-bdd-users-guide.md` does not
  exist. The file is `docs/rstest-bdd-users-guide.md`.
- Observation (2026-12-01, `EP-M2`): the parser's four-character variant bug is
  reachable through the environment path even with the `.` and `@` cut. The
  enumeration's INV-clean check failed on `POSIX_1 aa`, which the parser reads
  as language `posix` plus the variant `1 aa`, because a four-byte variant
  beginning with a digit is never checked for the bytes after it. The plan's
  named cases (`en-1.ab`, `en-@abc`, an escape sequence) each contain a byte
  the cut removes or a subtag the parser rejects, so they do not by themselves
  discriminate the byte check. Two named cases that do were added: `POSIX_1 aa`
  and `en-1!ab`. Impact: D13's byte check now has named-case and enumeration
  evidence, not enumeration evidence alone.
- Observation (2026-12-01, `EP-M2`): `LanguageIdentifier::from_parts` is not
  reachable from `ortho_config`, because `ortho_l10n` re-exports only
  `LanguageIdentifier` and `langid!` and this plan may add no dependency. The
  spelling property instead generates the canonical display text from the
  generated subtags and compares it with the parsed value's display, so its
  oracle still never parses text, which was the point of the `from_parts`
  oracle.

## Decision log

Unless stated otherwise, each decision was made by the planner on 2026-11-24.

- D1. Decision: put the trait and implementations in
  `ortho_config/src/localizer/locale_resolver/` and re-export them at the crate
  root. Rationale: ADR-0015 keeps configuration policy in `ortho_config` and
  says consumers own the requested locale. `EnvSource` is in `ortho_config`, and
  `ortho_l10n` cannot depend on it. Placing only the trait in `ortho_l10n` was
  rejected because no runtime-only consumer exists to use it; moving it later
  behind a re-export would be compatible.
- D2. Decision: keep the trait infallible and `Send + Sync`. Rationale: design
  §5.1 and §5.2 fix this shape for `BootLocalizer`. The review's strongest
  alternative was a chain of sources returning `Option<LanguageIdentifier>`,
  with `BootLocalizer` owning the default. It would make a fallback
  distinguishable from a choice and remove the need for `ConfigLocaleResolver`,
  but it abandons the approved boot and merged methods. The ADR records it as
  rejected.
- D3. Decision: `EnvLocaleResolver::new` takes a `SharedEnvSource`, and
  `EnvLocaleResolver::from_process_env` is the only process-backed constructor.
  There is no `Default`. The environment is read on each `boot_locale` call;
  the type stores no snapshot. Rationale: injection is the repository rule and
  the named constructor keeps the ambient choice visible. Consequence for
  11.3.2: two calls may differ if the environment changes, so `BootLocalizer`
  must call `boot_locale` once per handle and define what `finalize(None)`
  returns from that value. The ADR and the trait documentation state this.
- D4. Decision: interpret a value as follows. Trim it, take the text before the
  first `.` or `@`, and trim again. If that base is exactly `C` or `POSIX`, the
  result is `en-US`. Otherwise parse the base under D13. Rationale: design §5.1
  asks for the example's rules "exactly", but the example contradicts the
  design's intent. Netsuke and the `sys-locale` crate both strip at the first
  `.` or `@`. Mapping `@latin` to a script subtag was rejected: it needs a
  table nobody has asked for. Design §5.1 is amended in `EP-M2`. The table
  lists every class of change; all other values keep the example's result
  (INV-extension).

  | Value                          | Example today           | `EnvLocaleResolver` |
  | ------------------------------ | ----------------------- | ------------------- |
  | `C.UTF-8`, `C@x`               | ignored                 | `en-US`             |
  | `POSIX.UTF-8`                  | language `posix`        | `en-US`             |
  | `POSIX@x`                      | ignored                 | `en-US`             |
  | `de_DE@euro`                   | ignored                 | `de-DE`             |
  | `ja_JP .UTF-8`                 | ignored                 | `ja-JP`             |
  | `en_1@ab`                      | malformed tag `en-1@ab` | ignored             |
  | other illegal byte in the base | malformed tag accepted  | ignored             |

- D5. Decision: skip a variable whose value names no locale and consult the
  next one. Rationale: POSIX says the first non-empty variable decides, and
  that the effect of an unrecognized value is unspecified, so skipping is
  permitted. It matches the example, Netsuke, and design §5.1. An empty value
  counts as unset, as POSIX and gettext require; a value of only whitespace is
  treated alike, following the example. Skipping a non-empty value emits
  `debug`, not `warn`: the `rage` project had to fix a defect in which
  `i18n-embed` logged an error in containers with no `LANG`. An unset or blank
  variable is never reported as ignored.
- D6. Decision: an explicit override is trimmed and parsed under D13 with no
  POSIX suffix rules. A blank override is no override. One that does not parse
  is no override and emits one `warn` event per call. Rationale: design §5.1
  ignores an unparsable override; this keeps that and makes it visible.
  Trimming is an addition to §5.1. Every canonical tag accepted by a Clap
  `value_parser!(LanguageIdentifier)` is accepted here. The sets differ in two
  ways: surrounding whitespace is accepted only here, and the malformed tags of
  D13 only by Clap. An application that wants an error parses at its own
  boundary. The level is `warn` because the user's stated intent is discarded,
  and `localizer/clap_error.rs` already warns for a missing translation. An
  application that promises JSON-only standard error must already filter
  library events, and the guide says so.
- D7. Decision: `ConfigLocaleResolver::new(primary, configured)` takes
  `Arc<dyn LocaleResolver>` and `Option<LanguageIdentifier>`. `boot_locale`
  delegates to the primary. `merged_locale` returns the valid explicit
  override, else the configured locale, else `primary.merged_locale(None)`.
  Rationale: the design says the locale is read "after the merge phase", so it
  must not affect boot. A typed value cannot be unparsable, and the caller that
  parsed it can name its source. Design §5.1 defines `explicit` as "supplied
  via flag or file", which makes the type redundant for a plain merged value:

  | Flow                                | Without it               | What it adds                 |
  | ----------------------------------- | ------------------------ | ---------------------------- |
  | `--locale` flag                     | `finalize(flag)`         | nothing                      |
  | locale in merged configuration      | `finalize(merged value)` | nothing                      |
  | flag kept apart from file           | caller combines them     | the precedence rule          |
  | `finalize_with(None, resolver)`     | not expressible          | carries the configured value |
  | resolver handed to other components | each repeats the rule    | carries the configured value |

  The type is kept for the last three rows, and design §5.1's sentence that it
  is what applications "most commonly want" is corrected in `EP-M1`. A
  late-bound closure, which could be given to `BootLocalizer::new` before the
  merge, was rejected for its hidden state. Forwarding raw text to the primary
  was rejected because an invalid flag would discard a valid configured locale
  and would warn twice.
- D8. Decision: `FixedLocaleResolver` uses the provided `merged_locale`.
  Rationale: the design gives it no different rule, and discarding explicit
  intent silently is worse than honouring it. A deployment that is not
  locale-aware passes `None`. Ignoring overrides, as Spring's type of the same
  name does, was rejected. The documentation says "fixed" means boot only.
- D9. Decision: do not add `with_fallback`. The fallback is `en-US`. Rationale:
  the first draft added it, but nobody asked for it, and with a French fallback
  an unset environment would mean French while `LC_ALL=C` meant English. An
  application with another base language writes its own resolver, as ADR-0015
  allows. Adding the method later is compatible.
- D10. Decision: replace the body of `hello_world::localizer::detect_locale`
  with `EnvLocaleResolver`, and delete the example's parser and variable list.
  Keep `DemoLocalizer` for 11.7.1. Rationale: two parsers with different rules
  would contradict design principle 1, and the example binary gives a real
  end-to-end route.
- D11. Decision: record D1 to D9 and D13 in one ADR, referenced from design
  §5.1, and list `EnvLocaleResolver` among the permitted `EnvSource` readers in
  the developers' guide.
- D12. Decision: no Verus or Kani artefact. See "Formal verification decision".
- D13. Decision: one private `parse_tag` serves the environment and override
  paths. It rejects text containing any byte outside ASCII letters, digits,
  `-`, and `_` before it calls `LanguageIdentifier::from_str`. Rationale: the
  parser admits punctuation and control characters, and 11.3.2 will place tags
  in catalogue paths, logs, and terminals. A typed value given to
  `ConfigLocaleResolver` or `FixedLocaleResolver` is the caller's
  responsibility, and the documentation says so. Full RFC 5646 validation was
  rejected as out of proportion.
- D14. Decision: each `EnvLocaleResolver::boot_locale` call emits one `debug`
  event naming the variable that decided and whether it held a tag or a
  portable name, or that the fallback applied. Rationale: an operator asking
  "why is this in English?" needs the deciding variable. Boot usually precedes
  subscriber installation, so this event is often unseen; a later
  `merged_locale(None)` reads again and emits again. The plan claims no more
  than that. The override path has no such event.
- D15. Decision: provide no blanket implementations for `Arc<T>`, `Box<T>`, or
  `&T`. Rationale: `Localizer` has none, and consumers hold
  `Arc<dyn LocaleResolver>`.
- D16. Decision (2026-11-30): follow PR #588's export shape. Declare a
  private `mod locale_resolver;` in `ortho_config/src/localizer/mod.rs`, between
  `mod clap_error_ids;` and `mod localization_ids;`, and add this re-export
  between the `clap_error_ids` and `localization_ids` re-exports:

  ```rust
  pub use locale_resolver::{
      ConfigLocaleResolver, EnvLocaleResolver, FixedLocaleResolver, LocaleResolver,
  };
  ```

  Add the same four names to `pub use localizer::{…}` in
  `ortho_config/src/lib.rs`, in the order `cargo fmt` produces. Each type then
  has exactly two public paths, `ortho_config::X` and
  `ortho_config::localizer::X`. `ortho_config::localizer::locale_resolver` is
  not public. Rationale: PR #588 makes `localizer` public and treats every
  localizer export as reachable at both paths, with a test. A separate public
  `locale` module, or a root-only export, would give the crate two conventions
  in one release. Making the submodule public was rejected because it would add
  a third path.
- D17. Decision (2026-11-30): start `EP-M1` from a `main` that contains #588.
  Rationale: the shared files would otherwise conflict twice, and the
  both-paths test (D16) needs `pub mod localizer`, which only #588 introduces.
  This plan must not make `localizer` public itself, because that decision
  belongs to #588. If #588 is still open at approval, the choice between
  waiting and stacking on its head is the user's (A10).
- D18. Decision (2026-11-30): place shared edits where #588's hunks do not.
  - Users' guide: "Resolve the user's locale" becomes the first H3 of
    "Localize help and parse failures together", before "Remove Unicode
    isolation marks from localized output". #588 appends "Translate or override
    clap parse errors" at the end of that section.
  - Developers' guide: one new paragraph in "CLI localization surface", before
    "The remaining proposals belong at clear ownership boundaries". #588 edits
    the proposal list after it. The list's `BootLocalizer` bullet stays,
    because the lifecycle remains 11.3.2's work.
  - `CHANGELOG.md`: `### Added (locale resolution)` follows #588's
    `### Added (clap error translations)` and precedes the `### Changed`
    subsections under `Unreleased`.
  - Registries: `guide-locale-resolver` goes alphabetically in
    `EXPECTED_EXAMPLE_IDS`, after `guide-load-first-outcomes` and before
    `guide-localization`. In the guide-ordered `STANDARD_RUST_EXAMPLES` and
    `SIMPLE_RUNS` it follows `guide-localization`. In BDD,
    `pub mod locale_resolver_steps;` precedes `pub mod localizer_clap_steps;`
    in `steps/mod.rs`, and the `scenarios!` binding for
    `locale_resolver.feature` sits beside the one for `localizer.feature`.
  - `scenario_state.rs` is not edited. #588 takes it to 392 lines, so the
    step context lives beside its steps, as `cargo_steps.rs` does.

  Rationale: each placement is also where a reader would look, and none adjoins
  a #588 hunk, so the order of the two merges does not matter for these files.
- D19. Decision (2026-11-30, approval): resolve A10's open sub-choice by
  stacking this branch on #588's head `7b3da836`, with the PR based on
  `11-2-1-ship-en-us-translations-for-clap-stable-error-matrix`, rather than
  waiting for #588 to merge. Rationale: at approval #588 was `OPEN`,
  `CHANGES_REQUESTED`, and `DIRTY` against `main`, so waiting had no bounded
  end, while stacking lets implementation proceed and the diff narrows to this
  plan's own changes once #588 merges and this branch is rebased onto `main`
  and retargeted. Consequence: this plan does not make `localizer` public
  itself (D17); the both-paths test depends on #588's `pub mod localizer;`.
- D22. Decision (2026-12-02, review rounds 1 to 3): propose an exception for
  the size tolerances rather than remove verification, pending the user's
  decision. Measured against the live stack base `870730b5`, excluding
  ExecPlans, at the final repair round: production 621 net lines against a 500
  limit, tests 1,843 against 1,400, documentation 350 against 550,
  configuration 0 against 10, files 34 against 40, and example source -53 where
  no growth is permitted. Earlier rounds measured 617/1,833/351 and
  621/1,878/361; the growth is the review's own repair work. The plan's
  comparison base is the merge base with `origin/main`, which for this stacked
  branch is `cbba0d03` and would count #588's inherited work; the stack base
  isolates this plan's own changes and is the proposed comparison, subject to
  confirmation. Options recorded: (a) grant the exception; (b) trim about 121
  production Rustdoc lines and 443 test lines, which would remove the
  enumeration, precedence, telemetry, or behavioural evidence the plan's review
  required; (c) split the plan, delaying completion. All three options are the
  user's decision. The required question could not be delivered from this
  session: two `AskUserQuestion` attempts were aborted by the runtime. The
  exception is therefore proposed here, with the decision request recorded, for
  the user and the PR gate rather than silently assumed. The test budget was
  planned at nearly three times production to absorb review repairs; the
  estimates undercounted Rustdoc and comment lines, and the overage is the
  mandated evidence rather than incidental growth. Resolved (2026-12-04): the
  user directed that outstanding recommendations be accepted and then directed
  the merge once the PR reached equilibrium. Both directives grant option (a):
  the size exception stands, and the stack base `870730b5` is the accepted
  comparison base. No verification was removed to meet the tolerances.
- D20. Decision (2026-12-01, `EP-M1`): split the locale telemetry capture
  harness out of `locale_resolver_cases/telemetry.rs` into
  `locale_resolver_cases/capture.rs`. Rationale: the plan's two telemetry
  halves plus a capture layer that records levels and spans exceed the
  repository's 400-line file cap, so the harness needs its own module. The
  test-file count rises from five to six, still well inside the 40-file
  tolerance. The harness stays private to the `locale_resolver` test binary.

## Outcomes & retrospective

### `EP-M1` retrospective (2026-12-01)

Delivered the `LocaleResolver` trait with its provided merge rule, the private
tag parser and override parser, `FixedLocaleResolver`, and
`ConfigLocaleResolver`, exported at both public paths. The trait is object
safe, open to downstream implementation, and carries runnable documentation for
every public item.

The largest unexpected cost was the shared compile queue, not the code: a cold
library check took 23 minutes and the first trybuild fixture build another 510
seconds, so the milestone's focused evidence was gathered in several background
runs. No implementation defect surfaced from those waits; the only red state
was the deliberately seeded negative controls.

What worked: writing the override rules once in a private helper meant the
default trait method and the configured resolver could not drift. What needed a
correction: the initial test steps named their fixture parameter `context`
while registering `locale_resolver_context`; rstest-bdd matches by name, so the
scenarios failed until the fixture and parameter agreed.

### `EP-M2` retrospective (2026-12-01)

Delivered `EnvLocaleResolver` over an injected `EnvSource`, the POSIX
interpreter, the live-read behaviour, closed-vocabulary telemetry, and both
public export paths. The 37,449-string enumeration reproduced the planning
run's counts exactly on its first green run, which is the strongest sign that
the implemented rules match the model the review checked.

The named cases were weaker than the plan assumed. Removing the byte check
alone did not fail `en-1.ab`, `en-@abc`, or the escape sequence, because the
`.` and `@` cut removes the first two and the parser rejects the third
regardless. The enumeration caught the removal on `POSIX_1 aa`; two named cases
that discriminate the byte check directly were added so the table, not just the
enumeration, guards D13.

The measured cost was infrastructure, not code: the worktree's `target/`
directory was deleted by another process mid-milestone, so the library, test,
and trybuild builds were repeated cold under a queue that reached 372 waiting
compilations. The milestone's code needed two compile fixes: `EventLabel` needed
`Clone`, and clippy required `const fn` on two test helpers.

### `EP-M3` retrospective (2026-12-01)

The example now has one POSIX interpreter, and it is the crate's. All three new
cases were red before the change and green after it, and no snapshot moved,
which is the acceptance criterion that mattered: the correction changes the
locale *selection* for the recorded inputs and nothing else about the rendered
copy.

The `POSIX.UTF-8` case turned out to be red for a different reason than the
plan predicted. The old parser read it as the language `posix`, so the
localizer found no catalogue and the binary rendered stock `clap` text. The
plan named the fault correctly but expected the English catalogue copy; the
test asserts the catalogue copy, so it failed. The correction makes the
expectation true.

### `EP-M4` retrospective (2026-12-01)

The documentation now matches the code. `ADR-0034` records the decisions and is
referenced from design §5.1 and both guides; the users' guide gains "Resolve
the user's locale" as the section's first H3; the developers' guide permits the
third `EnvSource` reader and states the reuse rule; the design document gains a
locale-resolution bullet; and the v0.12.0 migration guide gains an optional row
and a numbered adoption section. The contents index lists the ADR and this
plan, and roadmap 11.3.1 and its three sub-items are checked.

The tested guide example is registered in all three lists and both
documentation-example binaries pass (65 and 15 tests). The two acceptance
commands produce the promised copy through the built binary: `LC_ALL=C.UTF-8`
with a Japanese `LANG` renders the English catalogue copy, and `LANG` alone
renders Japanese. The structural checks are clean: no `std::env` call appears
in the locale-resolution module, and `EnvLocaleResolver` appears outside that
module only in the two re-export lists.

All requirements in the conformance basis are discharged: REQ-trait, REQ-env,
REQ-fixed, REQ-config, and REQ-opt-in by the shipped types and their tests; and
GAP-portable, GAP-malformed, GAP-observable, and GAP-scope by D4, D13,
D5/D6/D14, and D11 respectively.

## Context and orientation

Facts were gathered at `cbba0d03` (`origin/main` on 2026-11-24). Shared
surfaces were re-checked on 2026-11-30 against `origin/main` at `bacb1a10` and
the head of PR #588, `7b3da836`; "Coordination with #588" records the result.
Re-locate symbols by name rather than by line.

`ortho_l10n` is the localization runtime. It owns the `Localizer` trait and
`FluentLocalizer`, and re-exports `LanguageIdentifier` and `langid!` from the
`unic-langid` crate, built without its `serde` feature. `FluentLocalizer`
selects its embedded catalogue by language subtag only, so `ja` and `ja-JP`
behave alike, and `fr` fails with `UnsupportedLocale`. A resolver may therefore
return a locale with no catalogue; handling that belongs to 11.3.2.

`ortho_config/src/localizer/mod.rs` (21 lines on `main`, 25 with #588)
re-exports the runtime and adds Clap adapters: `clap_command/`,
`clap_error.rs`, and `localization_ids.rs`, plus `clap_error_ids.rs` with #588.
`ortho_config/src/lib.rs` (364 lines on both) declares `mod localizer;`, which
PR #588 changes to `pub mod localizer;`, and lists every public name in
`pub use localizer::{…}`. No test snapshots the public API.

`ortho_config/src/env_source.rs` defines `EnvSource`, whose
`get(&self, key: &str) -> Option<OsString>` looks up one name. `ProcessEnv`
reads the live process and `MapEnv` holds a fixed map. `SharedEnvSource` is
`Arc<dyn EnvSource>`, and `process_env_source()` returns a shared `ProcessEnv`.
`EnvSource` requires `Debug`, and `MapEnv` prints no values.

`examples/hello_world/src/localizer.rs` (325 lines) holds `LOCALE_ENV_VARS`,
`detect_locale`, `parse_locale_from_env`, and `parse_posix_locale`. The last
trims, maps exactly `C` and `POSIX` to `en-US`, takes the text before the first
`.`, and parses it. `detect_locale` reads `LC_ALL`, `LC_MESSAGES`, and `LANG`
through `std::env::var`, and falls back to `en-US`. Its only caller is
`DemoLocalizer::new`. The module header lists the variables in the wrong order.
`examples/hello_world/tests/localised_help.rs` (373 lines) and
`localised_help_bdd.rs` run the binary with a controlled environment. The
package has two binaries, so `cargo run` needs `--bin hello_world`; the README
commands at lines 119 to 132 omit it and fail today.

Telemetry convention: no explicit target; an `event = "area.action"` field and
fields drawn from closed vocabularies. The shared test helper
`ortho_config/tests/support/tracing_capture.rs` records neither levels nor
spans, so the new tests carry their own small recording layer (see the pattern
in `ortho_config/tests/localized_parse.rs`). No metrics are added, because the
module performs no operation whose rate an operator would track.

Unit tests use a sibling `*_tests.rs` file declared with
`#[cfg(test)] #[path = "posix_tests.rs"] mod tests;`. Behavioural tests live in
`ortho_config/tests/features/*.feature`, bound in
`tests/rstest_bdd_support/behaviour/scenarios.rs`, with steps in
`behaviour/steps/` and contexts either in `scenario_state.rs` (364 lines, 392
with #588) or, as in `cargo_steps.rs`, beside the steps. Editing a `.feature`
file does not trigger a rebuild, so touch `tests/rstest_bdd.rs`. Step text must
not begin "the environment variable", which overlaps existing `DDLINT_*` steps.

Coordination with #588. PR #588 (roadmap 11.2.1, open and ready for review at
`7b3da836`) edits the same localizer files as this plan and changes their
export convention (D16). This plan therefore follows it, sequences after it
(D17), and places shared edits away from its hunks (D18). Its other shared
edits concern clap errors and need no change here. They are the `hello_world`
clap-error unit test, whose hunk spans lines 275 to 296 of
`examples/hello_world/src/localizer.rs` on `main`, ending fifteen lines before
the `parse_posix_locale` table this plan deletes at line 311; the README hunk
at lines 98 to 109, which ends before the commands this plan edits at lines 119
to 132 and the precedence paragraph at line 135; and design §6. To repeat the
comparison, run:

```sh
H=origin/11-2-1-ship-en-us-translations-for-clap-stable-error-matrix
git diff --stat "$(git merge-base origin/main "$H")" "$H" -- \
  ortho_config/src/lib.rs ortho_config/src/localizer \
  ortho_config/tests/rstest_bdd_support ortho_config/tests/documentation_examples* \
  docs/users-guide.md docs/developers-guide.md docs/cli-localization-design.md \
  docs/v0-12-0-migration-guide.md CHANGELOG.md examples/hello_world
```

`ortho_config/tests/localization_trybuild.rs` is a trybuild binary already
listed in `.config/nextest.toml`; adding a fixture to it needs no configuration
change. A new ordinary test binary needs no listing.

A Rust fence in `docs/users-guide.md` is a complete program with `fn main`,
preceded by `<!-- tested-example: id -->`. Its identifier goes in three lists:
`EXPECTED_EXAMPLE_IDS` in `ortho_config/tests/documentation_examples_tests.rs`,
compared for exact equality; `STANDARD_RUST_EXAMPLES` in
`ortho_config/tests/documentation_examples_rust_tests.rs`, which compiles it;
and `SIMPLE_RUNS` in
`ortho_config/tests/documentation_examples/simple_runs.rs`, which runs it and
compares standard output. The first list is alphabetical; the other two follow
the guide's order. `make test` does not run doctests; run them by hand.

Prior art, retrieved 2026-11-24: POSIX.1-2024 Base Definitions §8.2 (order
`LC_ALL`, the category variable, `LANG`; null values ignored; form
`language[_territory][.codeset][@modifier]`; unrecognized values unspecified);
the GNU gettext manual §2.3.1 and §2.3.2 (`C` and `C.UTF-8` disable
localization; `@variant` may be a script or dialect); the `sys-locale` crate's
`unix.rs` (strips at `.` or `@`, replaces `_`, performs no portable-name
mapping); and `str4d/rage` issue 156. The gettext `LANGUAGE` list is out of
scope: neither the roadmap nor the design names it.

Budget survey. The 32 files are: eight sources (`locale_resolver/` with
`mod.rs`, `fixed.rs`, `configured.rs`, `environment.rs`, `posix.rs`, and
`posix_tests.rs`, then `localizer/mod.rs` and `lib.rs`); five test files
(`locale_resolver.rs`, its two `locale_resolver_cases/` modules, the trybuild
fixture, and `localization_trybuild.rs`); four behavioural files; three
documentation-example registries; three example files; and nine documents,
including the v0.12.0 migration guide. Comparable history: 11.1.1 landed as 31
files and 2,240 insertions, and 11.1.2 as 57 files and 2,951 insertions, both
including ExecPlans. 11.1.3 set 25 files and 2,500 lines and reached 50 and
4,073; 9.1.1 set 2,500 and was granted an exception at 8,695. Neither limit was
raised repeatedly; both overran because tests and review repairs were
under-counted. This plan therefore budgets tests separately, at nearly three
times production, with about a third as contingency.

Signposts. Documents: `docs/cli-localization-design.md` §1.1, §1.2, §5;
`docs/design.md` §4.12; `docs/localizable-rust-libraries-with-fluent.md` (the
application is the sole authority on locale);
`docs/reliable-testing-in-rust-via-dependency-injection.md`;
`docs/rust-testing-with-rstest-fixtures.md`; `docs/rust-doctest-dry-guide.md`;
`docs/rstest-bdd-users-guide.md`;
`docs/complexity-antipatterns-and-refactoring-strategies.md`;
`docs/agent-native-cli-design.md` (protocol identifiers are never localized);
`docs/cargo-orthohelp-design.md`, `docs/improved-error-message-design.md`,
`docs/clap-dispatch-and-ortho-config-integration.md`, and
`docs/scripting-standards.md` (no constraint on this change; no script is
added); and `docs/documentation-style-guide.md`. Skills: `leta` or
`codegraph-mcp` for navigation; `rust-router`, then `rust-types-and-apis`,
`rust-unit-testing`, and `proptest`; `arch-decision-records` for the ADR;
`addressing-whitaker-findings` if Whitaker objects; `commit-message`; and
`sdlc-implementation` to execute. Run full gates through `scrutineer`.

## Conformance basis

There is no Terms of Reference document. Upstream artefacts at `cbba0d03`:
`docs/roadmap.md` 11.3.1; `docs/cli-localization-design.md` (status: proposed)
§1.1, §1.2, §5.1, §5.2; ADR-0015; RFC 0001 §5.3; and `AGENTS.md`.

- REQ-trait: `LocaleResolver` exists with `boot_locale` and `merged_locale`.
- REQ-env: `EnvLocaleResolver` consults `LC_ALL`, then `LC_MESSAGES`, then
  `LANG`, with POSIX normalization and the `C` and `POSIX` special cases.
- REQ-fixed: `FixedLocaleResolver` wraps one identifier.
- REQ-config: `ConfigLocaleResolver` composes a primary with a locale read after
  the merge phase.
- REQ-opt-in: environment detection is documented and built as opt-in.
- GAP-portable: the example's rule and the design's "exactly" contradict the
  portable-locale intent (D4).
- GAP-malformed: the parser accepts tags with punctuation and control bytes
  (D13).
- GAP-observable: a rejected override or variable leaves no trace today.
- GAP-scope: the developers' guide does not permit a third `EnvSource` reader.

```plaintext
REQ-trait  -> design 5.1 -> D1, D2, D15   -> EP-M1 -> trybuild fixture, INV-explicit
REQ-trait  -> PR #588    -> D16, D17      -> EP-M1 -> both-paths export test
REQ-fixed  -> design 5.1 -> D8            -> EP-M1 -> INV-explicit table
REQ-config -> design 5.1 -> D7            -> EP-M1 -> INV-config, INV-boot, BDD
REQ-env    -> design 5.1 -> D3, D4, D5    -> EP-M2 -> INV-first, INV-base, INV-portable, BDD
REQ-env    -> D10                         -> EP-M3 -> localised_help.rs
REQ-opt-in -> design 1.1 -> D3            -> EP-M2 -> INV-names, construction search
REQ-opt-in -> roadmap 11.3.1              -> EP-M4 -> guide example and ADR
GAP-portable   -> D4       -> EP-M2 -> INV-portable, INV-extension; design 5.1 amended
GAP-malformed  -> D13      -> EP-M1 -> INV-clean
GAP-observable -> D5, D6, D14 -> EP-M1, EP-M2 -> INV-private
GAP-scope      -> D11      -> EP-M4 -> ADR and developers' guide
```

## Verification plan

### Abstract model

Let `Tag` be the set of language identifiers. A variable reading is one of
*unset*, *blank* (only whitespace), *non-Unicode*, *unrecognized*, or *usable
t*, for `t` in `Tag`. Let readings `v1, v2, v3` follow the order `LC_ALL`,
`LC_MESSAGES`, `LANG`:

```plaintext
boot(v1, v2, v3) = t       where the first usable vi is usable t
                 = en-US   when no vi is usable

tag(s)       = none        when s has a byte outside [A-Za-z0-9_-]
             = parse(s)    otherwise
base(s)      = trim(text of trim(s) before the first '.' or '@')
interpret(s) = en-US       when base(s) is "C" or "POSIX"
             = tag(base(s)) otherwise

explicit(raw) = none       when raw is absent or blank
              = tag(trim(raw)) otherwise

merged_default(raw, boot)               = explicit(raw) or boot
merged_config(raw, configured, primary) = explicit(raw) or configured
                                          or primary.merged(none)
```

There are no preconditions on input text. The environment is read afresh on
each call, so each claim is about one `EnvSource` state.

### Invariants and lemmas

- INV-first (REQ-env): `boot` equals the first usable reading, else `en-US`.
- L-transparent: replacing any unusable reading with another unusable reading
  does not change `boot`.
- L-shadow: readings after the first usable one do not change `boot`.
- INV-base (REQ-env): for any `b` without `.` or `@`, and any suffix that begins
  with one of them, `interpret(b + suffix)` equals `interpret(b)`. For such a
  `b`, surrounding whitespace and exchanging `_` with `-` also do not matter.
- INV-portable (GAP-portable): a value whose base is `C` or `POSIX` is usable
  and means `en-US`, so it shadows later variables.
- INV-extension (GAP-portable): let `x` be the text the example would parse,
  that is, `trim(s)` before its first `.`. If the example accepts `s`, every
  byte of `x` is in `[A-Za-z0-9_-]`, and `base(s)` is not `POSIX`, then
  `interpret(s)` gives the same identifier. If `base(s)` is `POSIX`, the result
  is `en-US`.
- INV-clean (GAP-malformed): the text of any identifier obtained from the
  environment or an override contains only `[A-Za-z0-9-]`.
- INV-explicit (REQ-trait): an override that parses is returned by every shipped
  resolver. A blank or unparsable one gives the same result as none.
- INV-config (REQ-config): explicit, then configured, then primary's merged
  answer.
- INV-boot (REQ-config): `boot_locale` of a `ConfigLocaleResolver` equals that
  of its primary, whatever is configured.
- INV-live (D3): after the source changes, the next call reflects the change.
- INV-total: no function panics, for any text or native string.
- INV-private (GAP-observable): the exact sequence and level of events is that
  of D5, D6, and D14, once per consulted variable per call. No event or span
  carries input text.
- INV-names (REQ-opt-in): only the three named variables are looked up, in
  order, and none after the first usable one.

### Axioms (trusted, not verified here)

- AXIOM-parse: for text in `[A-Za-z0-9_-]`, `unic-langid` 0.9
  `LanguageIdentifier::from_str` is total and deterministic and treats `-` and
  `_` alike, and `Display` emits only `[A-Za-z0-9-]`. Source: its parser
  source. No round trip from `Display` is assumed. The tests use the real
  parser.
- AXIOM-env: `MapEnv::get` returns the value for the exact name, or `None`.
  `ProcessEnv` does too, except that Windows ignores case in names.
- AXIOM-std: `str::trim`, `str::split`, and `find_map` behave as documented.

### Methods per obligation

Commands appear under "Concrete steps" by milestone. Every module named here is
part of one integration binary, `ortho_config/tests/locale_resolver.rs`, with
submodules in `ortho_config/tests/locale_resolver_cases/` included by
`#[path]`, to keep link cost down.

- INV-first, L-transparent, L-shadow, INV-portable, INV-names. Method:
  exhaustive enumeration. Domain: eight class representatives (unset, empty,
  whitespace, non-Unicode, unrecognized, portable, portable with codeset,
  usable tag) for each of three variables, 512 states, with a distinct tag per
  variable. Oracle: a fold over class labels that never sees the strings. Each
  state also asserts the recorded lookup sequence, which identifies the winner
  where portable and fallback results coincide. The non-Unicode value is
  `ja_JP.` followed by byte `0xFF` on Unix and by `0xD800` on Windows, so that
  a lossy decode would make it usable. Artefact:
  `locale_resolver_cases/precedence.rs`. Non-vacuity: assert that 512 states
  ran and that each variable and the fallback won at least once. This is
  complete over representatives, not over strings. Negative controls: swap two
  names; stop at an unrecognized value; treat `C` as unset; decode lossily;
  read all three variables eagerly; change the fallback.
- INV-base, INV-portable, INV-extension, INV-clean. Method: bounded exhaustive
  enumeration of every sequence of up to five tokens from `C`, `POSIX`, `aa`,
  `1`, `_`, `.`, `@`, and a space, which is 37,449 strings, using the real
  parser. Oracle for INV-extension: a frozen copy of the example's parser in
  the test file. Artefact:
  `ortho_config/src/localizer/locale_resolver/posix_tests.rs`. Non-vacuity:
  assert the string count, and that the oracle accepts some inputs, the
  interpreter newly accepts some, and some are portable; the planning program
  found 2,740, 4,236, and 3,078. Negative controls: strip only at `.`; compare
  the portable names before stripping; trim once; remove the byte check.
- INV-base over valid tags, INV-total, INV-clean. Method: `proptest`. One
  property generates the subtags, builds the tag's canonical display text from
  them, spells it with a random mixture of separators, case, and suffixes, and
  asserts that the interpreted value's display equals that text, so the oracle
  never parses anything. `LanguageIdentifier::from_parts` would be the natural
  constructor, but `ortho_l10n` does not re-export the subtag types and this
  plan may add no dependency; the display-text oracle gives the same
  independence from `from_str`. A second feeds arbitrary strings and asserts
  only INV-total and INV-clean. Artefact: `posix_property_tests.rs`. Negative
  controls: an interpreter that returns `None` always; an interpreter that
  accepts only uppercase text, parsing its uppercased form.
- Named cases: one `rstest` table holds every row of D4's table, the
  well-formed non-languages (`und`, `english`, `unset`), `en-1.ab`, `en-@abc`,
  and an escape sequence. Artefact: `posix_tests.rs`.
- INV-explicit, INV-config, INV-boot. Method: `rstest` tables covering every
  combination of explicit (absent, blank, unparsable, valid) and configured
  (absent, present), with a recording primary whose boot and merged answers
  differ. Artefact: `ortho_config/tests/locale_resolver.rs`. Negative controls:
  prefer configured to explicit; return configured from `boot_locale`; call the
  primary's `boot_locale` from `merged_locale`; forward raw text to the primary.
- INV-live. Method: a named test with an `EnvSource` whose value changes between
  calls. Negative control: cache at construction.
- INV-private. Method: named tests that record levels, fields, and span
  attributes, and compare the whole event vector. The sentinel is
  `sentinel!value`, which cannot parse; the test first asserts that the event
  exists, then that no field or span holds the sentinel. Artefact:
  `locale_resolver_cases/telemetry.rs`. Negative controls: add the value to an
  event; change a level; add `#[tracing::instrument]`.
- REQ-trait object safety. Method: trybuild pass fixture implementing the trait
  outside the crate and holding each type as `Arc<dyn LocaleResolver>`.
  Artefact: `ortho_config/tests/trybuild/locale_resolver_public_paths.rs`.
  `EP-M1` covers two types; `EP-M2` adds the third.
- D16 export paths. Method: a named test,
  `resolvers_are_exported_through_both_public_paths` in
  `ortho_config/tests/locale_resolver.rs`, modelled on #588's
  `matrix_is_exported_through_both_public_paths`. It names each type through
  `ortho_config::localizer::` and through the crate root, and asserts that the
  two paths resolve to one type: a value built through one path is used where
  the other is expected. The trybuild fixture imports through both paths.
  Negative control: drop one name from `localizer/mod.rs`; the test must fail
  to compile.
- REQ-opt-in construction. Method: the search under "Validation and acceptance".
  A compile-fail fixture for `Default` was rejected because its expected
  diagnostic changes with the pinned nightly.

Property tests use the default case count and no committed seed unless a
failure is found; a found regression file is committed. Each negative control
is applied once by hand at its milestone, its failing test is recorded in
`Artefacts and notes`, and it is reverted with a reverse patch.

### Formal verification decision

Neither Verus nor Kani is selected. After D4 and D13 the contractual logic is a
short composition of a trim, a cut, a byte check, and a first-match over three
variables. The precedence space is finite over classes and is enumerated. The
text rules are enumerated to a bound that is known to expose the faults the
review found, against the real parser, and are then sampled beyond it. A Verus
proof would be about a model of strings that nothing refines to the executed
code, and the parser would stay an axiom, which is where the faults were. Kani
would spend its bound exploring the same third-party parser. Stating the lemmas
was still worthwhile: formulating INV-base exposed the missing second trim.
Revisit this decision if a later item adds the gettext `LANGUAGE` list or
matching against supported locales, whose unbounded sequences would justify a
proof. ADR-0017 tooling is installed and would then apply.

`insta` snapshots are not used, because no new output format exists. The
example's existing snapshots must not change.

### Suggested BDD features

Adopted with the existing `rstest-bdd` runner as
`ortho_config/tests/features/locale_resolver.feature`. The configuration
scenarios (REQ-config) arrive in `EP-M1`, and the environment scenarios
(REQ-env) in `EP-M2`. Run with
`cargo test -p ortho_config --test rstest_bdd locale`.

```gherkin
Feature: Locale resolution
  Applications choose a boot locale before parsing and a merged locale after
  configuration has been loaded.

  Scenario: A configured locale applies only after the merge
    Given the primary locale is en-GB
    And the configured locale is ja
    When the boot locale is resolved with configuration
    Then the resolved locale is en-GB
    When the merged locale is resolved without an override
    Then the resolved locale is ja

  Scenario: An explicit override beats the configured locale
    Given the primary locale is en-GB
    And the configured locale is ja
    When the merged locale is resolved with override fr-CA
    Then the resolved locale is fr-CA

  Scenario: An invalid override is ignored
    Given the primary locale is en-GB
    And the configured locale is ja
    When the merged locale is resolved with override not_a_locale!
    Then the resolved locale is ja

  Scenario: The message category overrides the general language
    Given the locale variable LC_MESSAGES is ja_JP.UTF-8
    And the locale variable LANG is en_GB.UTF-8
    When the boot locale is resolved from the environment
    Then the resolved locale is ja-JP

  Scenario: The portable locale disables localization
    Given the locale variable LC_ALL is C.UTF-8
    And the locale variable LANG is ja_JP.UTF-8
    When the boot locale is resolved from the environment
    Then the resolved locale is en-US

  Scenario: An unusable variable does not hide a usable one
    Given the locale variable LC_ALL is 12345
    And the locale variable LANG is ja_JP.UTF-8
    When the boot locale is resolved from the environment
    Then the resolved locale is ja-JP
```

## Plan of work

Each milestone follows Red-Green-Refactor. A missing Rust type fails by not
compiling, so first add each type with a body returning the undetermined tag
`und`, and observe failed assertions. Invariance and negative obligations
(INV-base, INV-total, L-transparent, L-shadow, "blank equals none", and "no
event") can pass against that stub. Their red evidence is the negative control
named beside them, not the stub. The trybuild fixture is also exempt.

### `EP-M1` Trait, fixed, and configured resolvers

First confirm D17. The repository squash-merges, so #588's head is never an
ancestor of `main`. Check instead that `gh pr view 588 --json state` reports
`MERGED`, that
`git grep -n 'pub mod localizer;' origin/main -- ortho_config/src/lib.rs`
matches, and that the comparison under "Coordination with #588" shows no change
to the export shape. Create `ortho_config/src/localizer/locale_resolver/mod.rs`
with the trait, the private `parse_tag` (D13) and `explicit_locale` (D6)
helpers, and module documentation; `fixed.rs`; and `configured.rs`. Make the
D16 edits to `localizer/mod.rs` and `lib.rs`, exporting `LocaleResolver`,
`FixedLocaleResolver`, and `ConfigLocaleResolver` now and `EnvLocaleResolver` in
`EP-M2`. The trait documentation says that a custom resolver should normally
override only `boot_locale`, so that it keeps the override rules and the
warning, and that a caller should call `boot_locale` once. Add
`ortho_config/tests/locale_resolver.rs`, the override half of
`locale_resolver_cases/telemetry.rs`, the trybuild fixture, and the
configuration scenarios with `behaviour/steps/locale_resolver_steps.rs`, which
holds its own `LocaleResolverContext` as `cargo_steps.rs` does, registered as
D18 describes. Use `googletest` matchers for classification and
`pretty_assertions` for equality. Correct design §5.1's description of
`ConfigLocaleResolver`, and note the typed value in §5.2. Every public item has
a runnable Rustdoc example.

### `EP-M2` `EnvLocaleResolver`

Add `posix.rs` with
`interpret_posix_locale(&str) -> Option<LanguageIdentifier>` and
`environment.rs` with the resolver, a private reading enum, and the event
helper. Add `posix_tests.rs`, `locale_resolver_cases/precedence.rs`, the
variable half of the telemetry tests, the third trybuild type, the
`EnvLocaleResolver` names in both re-export lists and the both-paths test, and
the environment scenarios. The red run of the 512-state test fails on its first
state, where the fallback `en-US` is expected and `und` returned. The
type-level documentation says that detection is opt-in and lists daemons,
embedded interfaces, and Windows services as callers that should write their
own. Amend design §5.1: drop "exactly", give D4's rules, and state D13.

### `EP-M3` The example's end-to-end route

First extend the precedence table in `localised_help.rs` with red cases that
run the binary: `LC_ALL=C.UTF-8` and `LC_ALL=POSIX.UTF-8`, each with Japanese
`LANG`, give the English catalogue copy, and `LANG=ja_JP@x` gives Japanese. The
file has 27 lines of headroom. Then change
`examples/hello_world/src/localizer.rs`: `detect_locale` becomes
`EnvLocaleResolver::from_process_env().boot_locale()`; delete `LOCALE_ENV_VARS`,
`parse_locale_from_env`, `parse_posix_locale`, and their table test; and
correct the module header. Add `--bin hello_world` to the README commands,
describe the portable and modifier rules there, and add the `CHANGELOG.md`
entry under `Unreleased` as `### Added (locale resolution)`, placed as D18
describes. All existing snapshots must be unchanged.

### `EP-M4` Documentation and closure

Write the locale-resolution ADR and index it, and this ExecPlan, in
`docs/contents.md`. Reference the ADR from design §5.1. Add "Resolve the user's
locale" as the first H3 of the localization section of `docs/users-guide.md`
(D18). It states that environment detection is opt-in and who should not use
it, the variable order, the portable and modifier rules, how to validate an
override with Clap, when `ConfigLocaleResolver` is needed, and that a rejected
override warns, which matters to an application promising JSON-only standard
error. Register `guide-locale-resolver` in the three lists named above, in the
positions D18 gives, with empty expected output. Update
`docs/developers-guide.md` ("CLI localization surface", with the new paragraph
placed as D18 describes, and "Environment access boundary", with the reuse
rule: new locale sources implement `LocaleResolver`; the POSIX interpreter and
`parse_tag` are private to the module) and `docs/design.md` §4.12. In
`docs/v0-12-0-migration-guide.md`, which now exists, add an **Optional** row to
"Impact at a glance" and a final numbered section on adopting a resolver.
Nothing released changes behaviour, and the example is not published, so no row
is **Required**. Add the row after any rows #588 adds. Search for stale claims
with `grep -rn 'parse_posix_locale\|LocaleResolver\|LC_MESSAGES' docs examples`,
ignoring completed ExecPlans. Mark roadmap 11.3.1 and its three sub-items done.

## Milestones and plateaus

Each boundary check is: assigned requirements are met; the trait still matches
design §5.1; upstream assumptions hold; no public item beyond the list below,
no dependency, and no manifest changed; no trust boundary or persisted format
changed; and trace links are current. The compatibility decision for every
milestone is *none*: the API is new and pre-1.0.

- `EP-M1`. End state: a usable trait with two resolvers that read nothing from
  the process. Discharges REQ-trait, REQ-fixed, REQ-config, GAP-malformed.
  Evidence: `locale_resolver` tables, override telemetry, trybuild, and three
  scenarios. Recovery: revert the commit. Remaining: REQ-env.
- `EP-M2`. End state: all three resolvers work against an injected environment,
  and design §5.1 agrees with the code. Discharges REQ-env, GAP-portable,
  GAP-observable, and the construction half of REQ-opt-in. Evidence: 512
  states, 37,449 strings, properties, telemetry, and three scenarios. Recovery:
  revert the commit. Remaining: example and guides.
- `EP-M3`. End state: one POSIX interpreter in the workspace, exercised through
  a real process. Evidence: `localised_help`. Recovery: revert; the example
  returns to its own parser. Remaining: guides and ADR.
- `EP-M4`. End state: documentation matches code. Discharges the documentation
  half of REQ-opt-in, and GAP-scope. Evidence: documentation-example tests and
  the stale-claim search. Remaining: none.

## Concrete steps

Run from the repository root. Run each milestone's command for its red and
green stages.

```sh
# EP-M1
cargo test -p ortho_config --test locale_resolver --test localization_trybuild
cargo test -p ortho_config --test rstest_bdd locale
cargo test -p ortho_config --doc locale_resolver
# EP-M2, in addition
cargo test -p ortho_config --lib locale_resolver
# EP-M3
cargo test -p hello_world --test localised_help --test localised_help_bdd
# EP-M4
cargo test -p ortho_config --test documentation_examples_tests
cargo test -p ortho_config --test documentation_examples_rust_tests
```

After each milestone, format documentation with `make fmt`, then run these in
order through `scrutineer`, one at a time, for example:

```sh
set -o pipefail
make check-fmt 2>&1 | tee "/tmp/check-fmt-ortho-config-$(git branch --show-current).out"
```

```sh
make check-fmt
make lint
make test
```

For changed Markdown, also run `make markdownlint` and `make nixie`. Commit
after each milestone passes.

## Validation and acceptance

- Each focused command passes. Each behavioural test was seen to fail first
  against the stub, and each invariance test against its negative control.
- The first command below prints the English catalogue copy ("layered
  greetings"); before this change it prints Japanese. The second prints
  Japanese, as before.

```sh
run="cargo run -p hello_world --bin hello_world -- --help"
env -u LC_MESSAGES LC_ALL=C.UTF-8 LANG=ja_JP.UTF-8 $run
env -u LC_ALL -u LC_MESSAGES LANG=ja_JP.UTF-8 $run
```

- `grep -rn 'std::env' ortho_config/src/localizer/locale_resolver` prints
  nothing.
- `grep -rn 'EnvLocaleResolver' ortho_config/src ortho_config_macros/src` finds
  only the new directory and the two re-export lists.
- `make check-fmt`, `make lint`, `make test`, `make markdownlint`, and
  `make nixie` succeed. No Verus command applies (D12).

## Idempotence and recovery

Every step is an ordinary source edit and can be repeated. Restore a seeded
fault with a reverse patch, not `git checkout --`, which discards other
unstaged work. If a gate log stops without a diagnostic, treat the run as an
infrastructure failure and read the log before re-running.

## Artefacts and notes

Record red-run and negative-control transcripts here during implementation.

### `EP-M1` (2026-12-01)

Green evidence, all against the unmodified implementation:

- `cargo test -p ortho_config --test locale_resolver`: 27 passed, 0 failed.
- `cargo test -p ortho_config --test localization_trybuild`: 1 passed; the
  fixture compiles through both public paths and as `Arc<dyn LocaleResolver>`.
- `cargo test -p ortho_config --test rstest_bdd locale`: 3 behavioural
  scenarios passed.
- `cargo test -p ortho_config --doc locale_resolver`: 8 doctests passed.

Negative controls, each applied once to `configured.rs`, its failing tests
observed, and the change reverted:

1. Prefer the configured locale to the explicit override. Failed
   `a_configured_resolver_prefers_explicit_then_configured_then_primary::case_4_valid_override_configured`
   and
   `telemetry::a_configured_resolver_warns_once_and_keeps_the_configured_locale`.
2. Answer `boot_locale` from the configured locale. Failed
   `a_configured_resolver_boots_from_its_primary::case_1_configured` and
   `shipped_resolvers_can_be_held_as_trait_objects`.
3. Ask the primary's boot moment from `merged_locale`. Failed the three
   unconfigured fallback cases (`case_5`, `case_6`, `case_7`).
4. Forward the raw override text to the primary. Failed nine tests, including
   every configured-precedence case and the rejection warning.

Logs: `/tmp/negative-control-{1,2,3,4}-ortho_config-11-3-1.out`.

Surprises during `EP-M1`:

- rstest-bdd resolves a step's scenario fixture by the step function's
  parameter *name*, not by the parameter type. A fixture declared as
  `fixtures = [resolver_context: LocaleResolverContext]` is found only by a
  parameter named `resolver_context`; naming it `context` reports the fixture
  as missing even though the type matches.
- `#[must_use]` on a trait method inside an `impl` block is a future hard
  error (`unused_attributes`). The attribute belongs on the trait declaration
  only.

## Interfaces and dependencies

The complete new public surface of `ortho_config`. Each item is reachable at
the crate root and through `ortho_config::localizer` (D16), and nowhere else:

```rust
pub trait LocaleResolver: Send + Sync {
    fn boot_locale(&self) -> LanguageIdentifier;
    #[must_use]
    fn merged_locale(&self, explicit: Option<&str>) -> LanguageIdentifier { /* D6 */ }
}

#[derive(Debug, Clone)]
pub struct EnvLocaleResolver { /* private */ }
impl EnvLocaleResolver {
    #[must_use]
    pub const fn new(env: SharedEnvSource) -> Self;
    #[must_use]
    pub fn from_process_env() -> Self;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedLocaleResolver { /* private */ }
impl FixedLocaleResolver {
    #[must_use]
    pub const fn new(locale: LanguageIdentifier) -> Self;
}

#[derive(Clone)] // Debug is written by hand with `finish_non_exhaustive`.
pub struct ConfigLocaleResolver { /* private */ }
impl ConfigLocaleResolver {
    #[must_use]
    pub const fn new(
        primary: Arc<dyn LocaleResolver>,
        configured: Option<LanguageIdentifier>,
    ) -> Self;
}
```

Each constructor is `const` only where the compiler accepts it. Events, all
without input text:

- `locale.boot_resolved` at `debug`: `variable` (`LC_ALL`, `LC_MESSAGES`,
  `LANG`, `none`) and `form` (`tag`, `portable`, `fallback`);
- `locale.variable_ignored` at `debug`: `variable` and `reason` (`non_unicode`,
  `unrecognized`); and
- `locale.override_rejected` at `warn`.

Dependencies: none added.

## Revision note

2026-11-24, first draft: written from four reconnaissance surveys and prior-art
research.

2026-11-24, design review: three seats (API, verification, and executability)
returned "proceed with conditions" or "revise before approval". Changed: a
false parser axiom replaced by a byte check (D13); INV-base and INV-extension
corrected and checked against the real parser; `with_fallback` removed (D9);
the redundancy of `ConfigLocaleResolver` disclosed (D7); a deciding-variable
event added (D14); sampled near misses replaced by bounded enumeration; BDD
scenarios moved beside the code they cover; red evidence for invariance tests
redefined; and guide registries, acceptance commands, file budget, and lint
attributes corrected. Not adopted: a compile-fail fixture for `Default`, a
non-Unicode child-process case (the `MapEnv` case takes the same path, and the
example's test file is near its cap), an unconditional migration note, and
lowering the override event to `debug`; each reason is recorded above.
Remaining work: approval, then `EP-M1` to `EP-M4`.

2026-11-30, alignment with #588: the user asked for the shared localizer and
public export edits to match open PR #588. Changed: the export shape now
follows #588's public `localizer` module, with a both-paths test (D16);
implementation is sequenced after #588 (D17); and every shared edit is placed
apart from #588's hunks (D18, approval item A10). Context facts were refreshed
against `main` and #588. `main`'s new ADR-0028 and the existing v0.12.0
migration guide changed the ADR risk and `EP-M4`. Budgets: 32 files and 430
documentation lines, both within their limits. The verification design and the
milestones are otherwise unchanged. Remaining work: approval, then `EP-M1` to
`EP-M4`.

2026-12-01, `EP-M1` complete: the trait, `FixedLocaleResolver`, and
`ConfigLocaleResolver` landed with their tests, the trybuild fixture, and the
configuration scenarios. The capture harness gained its own module (D20), so
the test-file budget is 33 rather than 32. Focused evidence and the four
negative-control transcripts are recorded under `Artefacts and notes`.
Remaining work: `EP-M2` to `EP-M4`.

2026-12-01, `EP-M2` complete: `EnvLocaleResolver`, the POSIX interpreter, the
512-state precedence suite, both properties, the environment telemetry, the
third trybuild type, and the environment scenarios landed. Two named cases were
added to make the byte check's evidence direct (`Surprises & discoveries`).
Remaining work: `EP-M3` and `EP-M4`.

2026-12-01, `EP-M3` complete: `hello_world` detects its locale through
`EnvLocaleResolver`, its own parser and table test are deleted, the README
commands name the binary, and `CHANGELOG.md` gains the locale-resolution entry.
Remaining work: `EP-M4`.

2026-12-01, `EP-M4` complete: ADR-0031 and every guide, index, migration, and
roadmap entry landed, the guide example is registered and exercised, and the
end-to-end acceptance commands passed. The plan is complete.

### `EP-M2` (2026-12-01)

Green evidence, all against the unmodified implementation:

- `cargo test -p ortho_config --lib localizer::locale_resolver`: 26 passed.
  This includes the 37,449-string enumeration, which pins the planning run's
  counts exactly: 2,740 accepted by the former example parser, 4,236 newly
  accepted, and 3,078 portable.
- `cargo test -p ortho_config --test locale_resolver`: 37 passed, including
  all 512 precedence states with their lookup sequences, the live-source test,
  the environment telemetry sequence, and the both-paths export test.
- `cargo test -p ortho_config --test rstest_bdd locale`: 6 scenarios passed.
- `cargo test -p ortho_config --doc locale_resolver`: 11 doctests passed.

Negative controls, each applied once and reverted:

1. Swap `LC_ALL` and `LC_MESSAGES`. Failed
   `precedence::every_class_combination_resolves_by_posix_order`.
2. Stop at an unrecognized value instead of consulting the next variable.
   Failed the same precedence test.
3. Treat `C` and `POSIX` as unset. Failed the same precedence test.
4. Decode a non-Unicode value lossily. Failed the same precedence test,
   because the lossy replacement follows the `.` and the prefix becomes a
   usable tag.
5. Read all three variables before deciding. Failed the same precedence test,
   on the recorded lookup sequence.
6. Change the fallback to `en-GB`. Failed the same precedence test.
7. Cut only at `.`. Failed the `modifier` and `portable_posix_modifier` named
   cases, the spelling property, and the enumeration.
8. Compare the portable names before stripping the suffix. Failed four
   portable named cases and the enumeration.
9. Trim only before the cut. Failed the `space_before_codeset` named case and
   the enumeration.
10. Remove the byte check. Failed the `POSIX_1 aa` and `en-1!ab` named cases
    and the enumeration, which reports `POSIX_1 aa` producing `posix-1 aa`.

Logs: `/tmp/lib-tests-ortho_config-11-3-1-epm2.out`,
`/tmp/locale-resolver-integration-epm2.out`, `/tmp/rstest-bdd-epm2.out`,
`/tmp/doc-epm2.out`.

Negative-control hygiene: the seeded faults made proptest persist one
regression seed under `ortho_config/proptest-regressions/`. That seed records a
case only a deliberately broken build failed, so it was deleted rather than
committed; a committed seed is reserved for a real property failure.

Gate evidence at the `EP-M2` tip (`22b6d2cc`, code unchanged by this
documentation append):

- `make check-fmt`, `make markdownlint`, and `make nixie` pass.
- `make lint` passes: rustdoc, Clippy, Whitaker, and 100% docstring coverage.
- `make test` passes end to end (warmup, workspace tests, and pytest: 128
  passed, 5 skipped). Logs: `/tmp/lint-tip-epm2.out`,
  `/tmp/test-gate-epm2-rerun.out`, `/tmp/markdownlint-tip.out`,
  `/tmp/nixie-tip.out`.

Two `cargo-orthohelp` suites failed on their first cold run, and both were
infrastructure, not code. `compile_time` exceeded its 900-second child budget
once under a 372-entry compiler queue and passed at 464 seconds when warmth
returned. The golden agent-context suite exceeded its 480-second budget; run
directly without that budget, the same bridge build completed in 519 seconds
and produced correct output (`/tmp/orthohelp-bridge-proof.out`), and the suite
then passed 41/41 in 207 seconds. Recovery followed the stale-marker
instruction: the marker's pid was confirmed dead, the marker deleted, and the
suite rerun.

### `EP-M3` (2026-12-01)

Red evidence, recorded before the example changed
(`/tmp/hello-world-red-epm3.out`):

- `LC_ALL=C.UTF-8` with `LANG=ja_JP.UTF-8` produced the Japanese catalogue
  copy, because the old parser rejected `C.UTF-8` and fell through to `LANG`.
- `LC_ALL=POSIX.UTF-8` with `LANG=ja_JP.UTF-8` produced stock English `clap`
  text rather than the English catalogue copy, because the old parser read the
  value as the language `posix`, which has no catalogue.
- `LANG=ja_JP@x` produced English, because the old parser kept `@x` inside the
  tag and the parse failed.

Green evidence after the change (`/tmp/hello-world-green-epm3.out`): all 22
`localised_help` tests pass, including the three new cases, every existing
snapshot is unchanged, and both `localised_help_bdd` scenarios pass.

The change is one delegation: `detect_locale` now returns
`EnvLocaleResolver::from_process_env().boot_locale()`. `LOCALE_ENV_VARS`,
`parse_locale_from_env`, `parse_posix_locale`, and the parser's table test are
deleted, so the workspace holds one POSIX interpreter. The example README gains
`--bin hello_world` on every `cargo run` command it shows, which they needed
because the package has two binaries, and states the portable and modifier
rules. `CHANGELOG.md` gains `### Added (locale resolution)` in the position D18
gives it.

Final gate evidence at the completed tip (`e0c671ac`):

- `make check-fmt`, `make markdownlint` (including the spelling gate), and
  `make nixie` pass.
- `make lint` passes: rustdoc, Clippy, Whitaker, and 100% docstring coverage.
- `make test` passes end to end: 136 test binaries and pytest's 128 passed, 5
  skipped, with zero failures. The `locale_resolver` binary ran its 37 tests.
  Logs: `/tmp/lint-final.out`, `/tmp/test-final.out`, `/tmp/checkfmt-final.out`,
  `/tmp/markdownlint-final.out`, `/tmp/nixie-final.out`.
- The end-to-end acceptance commands, run against the built binary, print the
  English catalogue copy for `LC_ALL=C.UTF-8` with a Japanese `LANG`, and the
  Japanese copy for `LANG=ja_JP.UTF-8` alone.
- `grep -rn 'std::env' ortho_config/src/localizer/locale_resolver` prints
  nothing, and `EnvLocaleResolver` appears outside the module only in the two
  re-export lists.

### Rebase onto the live stack base and review repairs (2026-12-01)

PR #588's branch moved from `7b3da836` to `8a15ad46` while this plan was being
implemented, so the branch was replayed onto the live base. Range-diff showed
the four planning commits unchanged and the four implementation commits with
only context changes. Every authored source and test file is byte-identical to
the pre-rebase head; the differences are the base's new work plus two
corrections the move forced:

- The base consumed ADR-0028 through ADR-0030, so the locale-resolution ADR
  became ADR-0031, with every inbound link updated and the migration guide's
  adoption section renumbered to 9.
- The base had removed the 11.2.1 plan entry from the contents index. The
  conflict was resolved to the base's state, so that entry is not resurrected.

Hosted CodeScene flagged three new files. Each was repaired rather than
suppressed, and `cs delta --staged` then reported each file at 10.00 with no
findings:

- `posix_tests.rs`: Bumpy Road and String Heavy Function Arguments. The test
  now drives an `Enumerated` value type, and the properties moved to
  `posix_property_tests.rs` around a `TagCase`, which also brought each module
  back under the 400-line cap.
- `telemetry.rs`: duplicated unrecognized-variable tests merged into one
  `rstest` table.
- `locale_resolver_steps.rs`: step placeholders now parse into `LocaleCode`,
  `VariableName`, `VariableValue`, and `OverrideText` newtypes, as
  `cargo_steps` does.

A test flake surfaced while stressing the repaired suite: `tracing` caches each
event callsite's interest on its first hit, so a test that reaches an event
without a subscriber can disable that event for the whole process. Every
event-emitting call in the test binary now runs through
`capture::allow_events`, and five consecutive full binary runs passed.

Gate evidence at `d1553d23` plus the staged repairs: `make check-fmt`,
`make markdownlint`, `make nixie`, and `make lint` pass. The test gate was run
in three stages because the harness stops a command at two hours; together they
are the same target set as `make test`:

- `test-warmup` and
  `cargo test -p cargo-orthohelp --all-targets --all-features --no-fail-fast`:
  green after clearing a stale bridge marker and stopping orphaned test
  binaries that the capped run had left running.
- Workspace tests excluding the tool
  (`cargo test --workspace --all-targets --all-features --no-fail-fast
  --exclude cargo-orthohelp`):
  green; one identifier-artefact test exceeded its 913-second nested-build
  budget by 123 ms and passed in 223 seconds on its own once the target was
  warm.
- pytest: 128 passed, 5 skipped.

Logs: `/tmp/lint-rebased2.out`, `/tmp/cs-delta-staged2.out`,
`/tmp/test-stage1b-cargo-orthohelp.out`, `/tmp/documented-command-clean.out`,
`/tmp/test-stage2-workspace.out`, `/tmp/identifier-artefact-rerun.out`.

### Review-round repairs (2026-12-02)

The CodeRabbit completeness assessment
(`assessment EP-11-3-1-20261202-adb1c7bf-1`) returned "not yet complete" with
six findings. Five were valid and are repaired; the sixth is a size-tolerance
decision recorded as D22.

- Typed-locale guidance: `ConfigLocaleResolver`'s documentation and the
  users' guide now state that `value_parser!(LanguageIdentifier)` removes the
  parse failure but does not apply the resolver's byte restriction, so a caller
  whose tag reaches a path, log, or terminal owns that check.
- Windows non-Unicode fixture: the value is now `ja_JP.` followed by an
  unpaired surrogate, so a lossy decode would leave a usable prefix and the
  precedence oracle would catch it.
- Telemetry assertions: `assert_events` now checks the whole capture — the
  closed field vocabulary and the absence of every input value — instead of the
  reduced labels alone.
- Example README: the Japanese commands clear `LC_ALL` and `LC_MESSAGES` first
  on both Unix and Windows, because either outranks `LANG`.
- Verification record: the trybuild fixture now implements `LocaleResolver`
  for an external type, and the controls the plan names but the record lacked
  were run and are listed under `Artefacts and notes`.

### Second stack-base move (2026-12-02)

PR #588's branch moved from `8a15ad46` to `870730b5`, so the branch was
replayed again. The base now rewrites design §5.1 and §5.2 into RFC 0004
proposal language, restructures the v0.12.0 migration guide, and adds its own
ADR-0031 and ADR-0032. Consequences recorded here:

- Our ADR was renumbered from 0031 to ADR-0034, the next free number after the
  base's 0033, with every inbound link updated. This is the second number the
  same ADR has needed because the base kept consuming numbers.
- The plan's design §5.1 and §5.2 amendments were superseded by the base's
  rewrite. The shipped interpretation rules are stated in ADR-0034, the users'
  guide, the developers' guide, and the design document's §4.12 bullet, and the
  one normative sentence that still belongs in §5.1 (pointing at ADR-0034)
  remains there.
- The migration guide's locale adoption text became an "Adopt a locale
  resolver" subsection under "Adopt new capabilities", with a matching row in
  the guide's check table, because the base replaced the old numbered sections
  and priority table.
- CodeScene flagged the first complete-map telemetry rewrite for Code
  Duplication between the boot and ignored constructors and for String Heavy
  Arguments. One typed `Detail` dispatch now serves both events, and
  `cs delta --staged` reports the module at 10.00 with no findings.

### Negative controls from the assessment round (2026-12-02)

Each was applied once, its failing tests observed, and the change reverted.

| Control             | Seed                                                                                                            | Failing evidence                                                                                                                                                           |
| ------------------- | --------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| P1                  | `interpret_posix_locale` accepts only the portable names                                                        | `spelling_variants_name_the_same_locale` and the enumeration (`/tmp/control-P1.out`)                                                                                       |
| P-none              | `interpret_posix_locale` returns `None` always, the plan's first named control                                  | `spelling_variants_name_the_same_locale`, the enumeration, and 17 named cases (`/tmp/control-PNone.out`)                                                                   |
| P2                  | the byte check rejects ASCII uppercase                                                                          | `spelling_variants_name_the_same_locale`, the enumeration, and named cases (`/tmp/control-P2.out`)                                                                         |
| P-upper             | the property oracle returns the uppercased tag                                                                  | `spelling_variants_name_the_same_locale` (`/tmp/control-PUpper.out`)                                                                                                       |
| P-upper-interpreter | the interpreter accepts only uppercase text, parsing its uppercased form, the plan's exact second named control | `spelling_variants_name_the_same_locale` (`/tmp/control-PUpperInterpreter.out`)                                                                                            |
| T4                  | a boot event carries an extra `reason` field whose value is in the vocabulary                                   | the boot-event test, on the complete-map comparison (`/tmp/control-T4.out`)                                                                                                |
| L                   | `EnvLocaleResolver` caches its first answer                                                                     | `precedence::a_changed_source_is_observed_by_the_next_call` (`/tmp/control-L.out`)                                                                                         |
| L-construction      | `EnvLocaleResolver::new` resolves once and stores the answer, the plan's exact "cache at construction" control  | `precedence::a_changed_source_is_observed_by_the_next_call` (`/tmp/control-L2.out`)                                                                                        |
| T1                  | the boot event records the accepted environment value                                                           | six telemetry tests, including `the_boot_event_names_the_deciding_variable_and_form` and `a_portable_variable_decides_and_is_reported_as_portable` (`/tmp/control-T1.out`) |
| T2                  | the boot event is emitted at `info`                                                                             | the boot-event test (`/tmp/control-T2.out`)                                                                                                                                |
| T3                  | `#[tracing::instrument]` is added to `boot_locale`                                                              | the boot-event test, on the span assertion (`/tmp/control-T3.out`)                                                                                                         |
| E                   | `EnvLocaleResolver` is dropped from the module re-export                                                        | compile error `E0432: unresolved import localizer::EnvLocaleResolver` (`/tmp/control-E.out`)                                                                               |
| B1                  | `FixedLocaleResolver::boot_locale` returns `und`                                                                | the configured-locale behavioural scenario (`/tmp/control-B1-bdd.out`)                                                                                                     |
| B2                  | `EnvLocaleResolver::boot_locale` returns `und`                                                                  | the 512-state precedence test and three environment scenarios (`/tmp/control-B2-precedence.out`, `/tmp/control-B2-bdd.out`)                                                |

The trybuild fixture defines `ExternalResolver`, an implementor outside the
crate; holds `FixedLocaleResolver`, `EnvLocaleResolver`, and
`ConfigLocaleResolver` as `Arc<dyn LocaleResolver>`; and passes
(`/tmp/trybuild-external.out`).

### Parent merge and restack onto `main` (2026-12-04)

PR #588 merged as the squash commit `b2170af253b9a1d7a1cbabc141bceab80928eaf1`,
so GitHub retargeted this PR from the stack branch to `main`. `main` had also
advanced to `94a8c59603a844f5376dd544c8038146bd144fca` with the Markdown
formatter pin (#796) and the workflow-test changes (#803, #805).

The final parent head `320bc682` was not an ancestor of this branch: the parent
branch had been force-rewritten after the last replay, so the inherited base
`870730b5` no longer appeared in its history. The replay boundary is still
established by two independent reflogs. The parent branch's origin reflog shows
`870730b5` as a published fast-forward state before a later forced update, and
this branch's reflog shows its last replay finishing onto `870730b5`. The
executive series `870730b5..HEAD` contains 15 commits, no merges, and only this
plan's own work. Recovery refs were written under
`refs/agent-rebase/741restack-20261204140717/` before the rewrite.

The series was replayed with `git rebase --onto origin/main 870730b5` under the
repository's rebase safety options. All 15 commits applied cleanly;
`range-diff` maps each one 1:1 with identical patches, and the net child patch
has the same patch ID as before the restack (`ddba21d9`), differing only in
context-line offsets from `main`'s newer commits. The restacked candidate
contains no file deletion or rename relative to `main`.

The squash also introduced `docs/unreleased-migration-notes.md` for changes
merged after the published v0.12.0 release. This plan's locale support is
unreleased, so its migration section moved from
`docs/v0-12-0-migration-guide.md` into that file, and the contents index and
the users' guide now name locale resolution among those notes.
