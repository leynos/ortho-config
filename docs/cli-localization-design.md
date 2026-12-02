# CLI localization surface design

Status: living design. Phase 11.1 and the ADR-0015 runtime extraction form the
implemented baseline. The wider lifecycle, composition, catalogue tooling, and
adapter contracts below remain proposed work unless explicitly identified as
shipped.

Netsuke's localization and internationalization feature set is the proposed
reference model for the remaining Phase 11 requirements. Its catalogue
selection, two-phase startup, typed messages, audit checks, and release-help
integration extend the original
[example feedback](feedback-from-hello-world-example.md). Weaver, Spycatcher
harness, podbot, and theoremc supply compatibility constraints and prospective
adoption cases; §3 distinguishes their current state from planned work.

[RFC 0004](rfcs/rfc-0004-localization-lifecycle-and-composition.md) defines the
runtime and lifecycle requirements (R1-R4).
[RFC 0005](rfcs/rfc-0005-localization-catalogue-and-cli-contracts.md) defines
the CLI and catalogue contracts (C1-C4).
[Proposed ADR-0032](adrs/adr-0032-phase-11-localization-reference-model.md)
records how this model applies ADR-0015's existing ownership boundary. Those
RFCs provide the immutable consumer evidence and acceptance matrices for this
design; they do not make the proposed interfaces shipped API.

The companion roadmap entries live in [roadmap.md](roadmap.md) phase 11.
Related background:

- [Architecting Localizable Rust Libraries with Fluent](localizable-rust-libraries-with-fluent.md);
- [Design Document: The `OrthoConfig` Crate](design.md);
- [Agent-native CLI assistance design](agent-native-cli-design.md);
- [Improved error message design](improved-error-message-design.md).

## 1. Purpose and scope

The reusable `ortho_l10n` runtime owns `Localizer`, `FluentLocalizer`, typed
arguments, formatting reports, and shared identifiers. `ortho_config`
re-exports those types and owns `LocalizeCmd`, localized parsing, configuration
integration, and Clap error adapters. Phase 11.1 already promoted the command
and parser helpers and generated identifiers for own configuration fields.

Remaining work must support selected catalogues with explicit fallback, startup
and merged snapshots, complete error contracts, mounted parser metadata, and
direct catalogue audits. The optional `i18n-embed` bridge lets an existing
application loader serve the same lookup boundary. It is not a prerequisite for
native Fluent composition, reporting, or migration.

### 1.1 Out of scope

Preserve the runtime/configuration split in ADR-0015. The following remain out
of scope:

- a translation editor or Translation Management System (TMS) integration;
- a runtime locale swapper that mutates a process-wide Fluent bundle in place;
- making environment-variable locale detection the only path (it must remain
  an opt-in policy, not a default that ships with the crate);
- replacing `i18n-embed` rather than bridging with it.

Applications retain product vocabulary, catalogue resources, regional and alias
preferences, global diagnostics, configuration discovery, and output routing.
The proposal does not require OrthoConfig to ship Netsuke's translations or
translate command tokens, configuration keys, or machine protocol identifiers.
Environment detection remains an opt-in resolver policy with injected inputs.

### 1.2 Snapshot-per-parse contract

Select one localizer snapshot at the start of a parse or request. The supplied
implementations must retain that locale and resource state until the operation
ends, even if the application publishes a replacement for later requests.
Applications own the swap primitive and re-read it only at request boundaries.

An `Arc` provides shared ownership, not immutability. Custom localizers and
loader adapters must satisfy an explicit no-mutation contract for published
snapshots (§7). A boot snapshot may be cloned and retained after finalization;
typestate controls handle completion, not the lifetime of every clone.
Command-line processes normally build before parsing, finalize after merging,
or complete a terminal startup outcome without loading configuration.

### 1.3 Adopter quick-start

The current adoption path builds a `FluentLocalizer` or supplies another
`Localizer`, localizes a `clap::Command`, and calls `LocalizedParse` or
`parse_localized_command`. Applications currently own bootstrap policy and
fallback composition. Configuration derives are optional for parser use.

The proposed path adds an injected resolver, selected-catalogue factory, and
boot handle (§5). Finalize after merging or explicitly complete a terminal
outcome. Add custom metadata mappings for existing namespaces (§8), and use the
bridge only when the application already owns an `i18n-embed` loader (§7). The
RFC acceptance matrices determine when consumers can replace their current
adapters; this quick-start is not a compilable example of unshipped APIs.

## 2. Design principles

1. **Consumer evidence determines shared mechanics.** Netsuke is the
   reference model; the other consumers test its generality.
2. **Preserve clap's rich diagnostics.** Localization must not strip the
   coloured usage tail, suggested alternatives, or context that clap renders.
   Prove the replacement strategy against Clap's public API before promising
   structured-context preservation (§6.4).
3. **Make coverage observable.** When a translation is missing or a clap
   `ErrorKind` is not in the matrix, the gap should be visible in tracing
   output and in tests, not silently masked by the en-US fallback.
4. **Composable lifecycles.** The proposal introduces resolver, factory, and
   optional adapter primitives that applications combine. Their interfaces
   expose the boot, merged, and terminal outcomes explicitly.
5. **Reuse application-owned resources.** An existing loader can serve both
   library and CLI messages through an optional adapter. Ordered fallback may
   require several bundles, each with its own catalogue locale.
6. **Scope discipline.** Stateful locale-switching APIs, hot reload, and
   bundle merging across processes are different problems and stay out of this
   crate.

## 3. Evidence base

RFC 0004 §2 and RFC 0005 §2 pin the source revisions reviewed on 2026-11-30.
The relevant state is:

- Netsuke separates `src/locale/resolution.rs` from
  `src/locale/catalogues.rs`, selects among 35 catalogues, and composes
  fallback in `src/cli/localization/mod.rs`. Its parser, release-help adapter,
  typed plural tests, direction tests, and build audit supply the reference
  cases. Its global localizer and catalogue preferences remain application
  policy; its subset audit and lost wrapper locale metadata are limitations.
- Weaver uses native Fluent lookup and en-US resources. Its configuration
  locale preserves Best Current Practice 47 (BCP 47) extensions, and its
  command metadata supplies custom help identifiers. Wider locale bootstrap
  remains planned.
- Spycatcher harness already uses promoted parser/command helpers through a
  compatibility adapter. It retains custom identifiers and per-command
  arguments, while library rendering accepts an application-owned
  `FluentLanguageLoader`. The bridge must preserve those contracts.
- podbot separates its feature-gated parser from its configuration model and
  has no Fluent catalogue at the reviewed revision. It is a prospective
  localization consumer, with stable enum tokens and forwarded arguments.
- theoremc already uses the promoted parser helpers with `NoOpLocalizer`,
  flattened globals, and a Cargo wrapper. Its library-first Fluent design and
  translated catalogues remain proposed work. They motivate injected context
  and stable machine diagnostics without establishing implemented translation.

These cases extend the example-promotion baseline. RFC 0004 requirements R1-R4
and RFC 0005 requirements C1-C4 define the behavioural contracts to generalize.

## 4. `LocalizeCmd`: a promoted extension trait

The promoted trait localizes command and argument metadata and recurses through
the mounted command tree. The following sketch summarizes its core methods;
§4.1 also describes the configurable base:

```rust
pub trait LocalizeCmd: Sized {
    /// Apply the localizer to this command and every subcommand in its tree.
    #[must_use]
    fn localize(self, localizer: &dyn Localizer) -> Self;

    /// Apply the localizer without recursing into subcommands. Intended for
    /// in-place rewrites after subcommand selection.
    #[must_use]
    fn localize_self(self, localizer: &dyn Localizer) -> Self;
}

impl LocalizeCmd for clap::Command { /* ... */ }
```

The recursion covers, for every command in the tree:

- `about` and `long_about`;
- `override_usage`;
- `version` and `long_version` (when the application opts in by registering
  a `<command>.version` identifier in its catalogue — otherwise the stock clap
  value is preserved);
- the help template footer (replacing the ad-hoc `after_long_help` pattern
  that downstream code uses today).

For each argument inspected and updated through `Command::mut_arg`:

- `help` and `long_help`, keyed `<command-path>.args.<arg-id>.help` and
  `<command-path>.args.<arg-id>.long_help`;
- `value_name`, keyed `<command-path>.args.<arg-id>.value_name`;
- per-value documentation for `clap::builder::PossibleValue` is exposed via
  the IR mechanism only; clap does not currently allow per-value help to be
  mutated post-hoc and the design defers this to a future iteration when clap
  supports it.

The 11.1.1 implementation does not localize clap's built-in `--help` and
`--version` argument text, per-`PossibleValue` help, or the `help_template`
layout string. Applications that need localized built-in flags can disable
clap's built-ins and provide explicit arguments in a later iteration. The
footer slots `after_help` and `after_long_help` are localized because clap
exposes setters for them on `Command`.

### 4.1 Identifier convention

The identifier shape is a documented pure function of the command path:

```text
<base>             ::= <root> "." <segment>...
<segment>          ::= command name as an ASCII Fluent identifier segment
<command id>       ::= <base> "." ( "about" | "long_about" | "usage" | "version" )
<argument id>      ::= <base> ".args." <arg id> "." ( "help" | "long_help" | "value_name" )
```

`<root>` is configurable via `LocalizeCmd::with_base("…")` (defaulting to the
binary name normalized to a Fluent identifier) so applications can share one
catalogue across multiple binaries by giving each a distinct prefix. The
canonical convention belongs to `ortho_l10n`. Its `message_id_for` and fallible
`try_message_id_for` compose the same identifiers; `ortho_config` re-exports
the actual runtime function. Derive diagnostics wrap the shared fallible
normalizer, keeping application lookup, constants, and documentation metadata
aligned without moving the IR into the runtime. See
[ADR-0015](adrs/adr-0015-localization-runtime-boundary.md) and
[ADR-0006](adrs/adr-0006-identifier-derivation-panics.md).

Identifier normalization is a documented function: lowercase American Standard
Code for Information Interchange (ASCII) letters pass through, ASCII digits,
hyphens, and underscores pass through unchanged, and any other character is
rejected. Underscores are preserved because Fluent identifiers allow
`[a-zA-Z0-9_-]` after the leading letter. Author-facing Fluent Translation List
(FTL) keys use dotted ids such as `hello_world.cli.about`; OrthoConfig's
load-time normalizer rewrites that to the runtime id `hello_world-cli-about`.
The canonical function `message_id_for(["hello_world", "cli"], "about")`
produces the same runtime id directly.

Two segments that normalize to the same identifier are a build-time error in
the macros crate and a runtime panic in `LocalizeCmd::localize` for hand-built
command trees (see [ADR-0006](adrs/adr-0006-identifier-derivation-panics.md)).
The derive's identifier-generation pass therefore enforces uniqueness at
compile time, and ADR-0006 records why the promoted runtime API panics rather
than returning `Result` when a hand-built command tree cannot produce unique
Fluent identifiers.

`OrthoConfigLocalization` exposes the localization base, all command-level
identifiers, and named argument-id records. The derive also delegates docs IR
through the mounted command path, so nested defaults agree with runtime lookup;
flattened fields remain excluded. Artefact emission is opt-in and described by
[ADR-0011](adrs/adr-0011-opt-in-identifier-artefact-emission.md);
`localized_default` remains deliberately deferred.

### 4.2 `try_parse_localized` helpers

```rust
pub trait LocalizedParse: clap::Parser {
    /// Equivalent to `Parser::try_parse`, but with localized error and metadata.
    fn try_parse_localized(localizer: &dyn Localizer) -> Result<Self, clap::Error> {
        Self::try_parse_localized_from(std::env::args_os(), localizer)
    }

    /// Equivalent to `Parser::try_parse_from`, but with localization.
    fn try_parse_localized_from<I, T>(iter: I, localizer: &dyn Localizer)
        -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone
    {
        Self::try_parse_localized_with_matches(iter, localizer)
            .map(|(value, _)| value)
    }

    /// Returns both the parsed struct and the raw `ArgMatches`.
    fn try_parse_localized_with_matches<I, T>(iter: I, localizer: &dyn Localizer)
        -> Result<(Self, clap::ArgMatches), clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone
    {
        parse_localized_command(Self::command().localize(localizer), iter, localizer)
    }
}

impl<P: clap::Parser> LocalizedParse for P {}
```

The blanket implementation removes the "copy this from the example" step. The
`*_with_matches` variant survives because OrthoConfig's
`load_and_merge_with_matches` requires the raw `ArgMatches`, which
`Parser::try_parse` discards.

The trait is the zero-configuration path for catalogues keyed by a command's
`bin_name`. Applications that need a custom root use the base-agnostic
primitive directly:

```rust
pub fn parse_localized_command<P, I, T>(
    command: clap::Command,
    iter: I,
    localizer: &dyn Localizer,
) -> Result<(P, clap::ArgMatches), clap::Error>
where
    P: clap::FromArgMatches,
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone;
```

Callers pass an already-localized command, such as
`Cli::command().with_base("acme.tool").localize(localizer)`. The unsuffixed
`try_parse_localized` method is the environment-reading variant; the older
example-only `_env` suffix is not part of the promoted API.

## 5. Locale-resolution lifecycle

Locale preferences can arrive before parsing, during configuration merging, or
from application policy. RFC 0004 R1-R3 separates preference resolution,
catalogue negotiation, and snapshot construction. The interfaces in this
section are proposals whose final additive shape must satisfy those contracts.

### 5.1 `LocaleResolver` trait

The proposed resolver exposes boot and merged preference resolution. Preserve
three distinct values: the application's full configured locale, its base
language identifier for negotiation, and the effective catalogue locale. A
`LanguageIdentifier` alone does not preserve Weaver's Unicode locale
extensions. Applications may retain their existing full-locale type and project
it explicitly; the resolver must not silently truncate that configuration.

The proposed implementations are:

- `EnvLocaleResolver`: opt-in, injected `LC_ALL`, `LC_MESSAGES`, then `LANG`
  lookup. Specify absent, empty, malformed, `C`/`POSIX`, encoding suffix, and
  modifier behaviour. Tolerant POSIX normalization is separate from strict
  explicit-tag validation; unsupported meaningful modifiers remain observable.
- `FixedLocaleResolver`: a supplied preference for deterministic tests or
  deployments without ambient locale policy.
- `ConfigLocaleResolver`: composition with the application's merged override.
  It neither loads configuration nor decides application-specific precedence.

Reuse `EnvSource` and a narrow injected system-locale seam. Applications supply
any early CLI hint and application-specific environment names. A hint must not
consume arguments or hide Clap validation errors. Netsuke's precedence and
script/region/alias rules are test policies, not universal defaults. Resolve
preferences before selecting registered catalogues; build each bundle under its
own catalogue locale.

The rules shipped in 11.3.1 are recorded in
[ADR-0034](adrs/adr-0034-locale-resolution-for-command-line-applications.md):
the interpretation, the rejected-override warning, the tag byte check, and the
decision to keep detection opt-in. That resolver discards a modifier and does
not preserve Weaver's full locale; keeping an unsupported but meaningful
modifier observable is future lifecycle work under RFC 0004, not a property of
the shipped `EnvLocaleResolver`.

### 5.2 `BootLocalizer` factory and `BootHandle` typestate

The factory accepts a resolver and an application-supplied construction seam
that can return an already selected localizer, ordered composition, and
selection metadata. A callback returning only resource strings for the
requested locale is insufficient when a different catalogue supplies those
strings. Keep the existing Fluent builder reusable inside that seam.

`build` yields a boot handle with a snapshot for parsing. The proposed handle
has three explicit dispositions:

| Disposition                   | Behaviour                                                                                                                           |
| ----------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| `finalize` or `finalize_with` | Apply merged preference, optionally with a fresh resolver, and return a final snapshot.                                             |
| Terminal completion           | End help, version, parse failure, or another application-defined startup outcome without a localization-induced configuration read. |
| Uncompleted drop              | Emit a bounded structured missed-completion event.                                                                                  |

_Table 1: Proposed boot-handle completion contract._

Choose the terminal method and state representation during 11.3.2. Typestate
can require an explicit handle transition; it cannot prevent a caller cloning
an exposed boot `Arc`. Implement completion tracking without specializing
`Drop` for one instantiation of a generic handle. Retained boot snapshots stay
usable and unchanged after finalization.

Build failure supplies a usable fallback and a structured diagnostic.
`build_failed()` describes the current handle's snapshot, so a successful final
rebuild clears that flag while the caller can retain the earlier report.
Attempt construction once per explicit transition. The factory owns no retry
loop, backoff timer, global localizer, logging subscriber, or output banner.
Applications decide whether and how to surface degraded-mode information.

### 5.3 Documented two-phase pattern

1. Resolve the boot preference from injected inputs and any application hint.
2. Negotiate catalogues and build the boot snapshot through the factory.
3. Localize the command and parse with that snapshot. For help, version, or a
   terminal error, complete the handle without forcing a configuration load.
4. On continuing execution, let the application load and merge configuration.
5. Finalize from the merged preference and publish the resulting snapshot for
   subsequent application/library messages. Previously rendered diagnostics and
   retained boot snapshots keep their original locale.

Netsuke and Spycatcher provide the two-phase evidence. RFC 0004 §4 names the
terminal, failed-construction, recovery, and simultaneous-snapshot acceptance
cases. The application continues to own discovery and process-exit policy.

### 5.4 Ordered composition and locale provenance

Task 11.3.4 adds ordered localizer composition to `ortho_l10n`. Applications
choose resource order, source fallback, and negotiation policy; native Fluent
consumers need neither a boot handle nor `i18n-embed` to use it. Preserve typed
arguments and each bundle's locale and isolation settings.

Try the next layer on a missing value or reported formatting failure. Keep
these outcomes distinct, and identify the actual supplier when known.
`Localizer::locale()` reports the selected primary catalogue when known; an
additive report carries requested preference and per-lookup fallback
provenance. Do not reinterpret `Option<String>` as direct coverage or invent
metadata for a provider that exposes none. RFC 0004 R3 defines compatibility
and evidence.

## 6. Widened clap-error coverage

The embedded source catalogue supplies translations for four clap `ErrorKind`
variants today (`MissingRequiredArgument`, `UnknownArgument`, `InvalidValue`,
`MissingSubcommand`). clap's `ErrorKind` is `#[non_exhaustive]` and stable clap
4.x exposes more variants. Consumers can supply additional translations;
otherwise the current adapter retains the original diagnostic and emits a
warning. That fallback does not establish exhaustive, source-verified coverage.

### 6.1 Complete en-US matrix

Task 11.2.1 proposes en-US translations for every raisable variant in the
supported Clap source: `InvalidValue`, `UnknownArgument`, `InvalidSubcommand`,
`NoEquals`, `ValueValidation`, `TooManyValues`, `TooFewValues`,
`WrongNumberOfValues`, `ArgumentConflict`, `MissingRequiredArgument`,
`MissingSubcommand`, `InvalidUtf8`, `Io`, and `Format`.
`DisplayHelpOnMissingArgumentOrSubcommand` keeps the existing
`clap-error-missing-subcommand` translation and its error exit status; treating
it as display-only would drop current non-English overrides. The two remaining
display-only variants (`DisplayHelp`, `DisplayVersion`) are recorded but
**not** translated — clap renders the help or version text itself, and the
matrix marks them with a `DisplayOnly` sentinel.

For each supported `clap_builder` source identity, the intended matrix has one
entry for every declared variant. Preserve the original exit and display
semantics, including help-on-missing-input; classification must not turn an
error into a successful help request.

#### 6.1.1 Pre-publication coverage gate

`clap::error::ErrorKind` is `#[non_exhaustive]`, so a clap release can add a
variant the matrix does not cover. The gate that detects this is a test-only
pre-publication check in this repository. It is not a build script, and it
makes no claim about consumer builds. A dependency's build script cannot
observe its dependent's dependency resolution, so the build-time variant
originally proposed here cannot be implemented; see
[ADR-0033](adrs/adr-0033-pre-publication-clap-coverage-gate.md) for the
evidence and the rejected alternatives.

The workspace lockfile does not prove a downstream workspace's resolution. A
package build script cannot simply assume that identity from a checked-in
manifest. The gate must state its measured boundary; a stronger consumer-build
guarantee requires a separately demonstrated mechanism. Unknown runtime kinds
retain their original error and produce a bounded report.

For the supported registry identity the check locates the source defining
`ErrorKind` through metadata: the crate root is the `src_path` reported for the
package's unique library target — never a path inferred from registry directory
names, and never the `src/lib.rs` default — and the walk starts there, follows
unconditional `mod` declarations, parses every file it reaches with `syn`, and
counts every top-level variant without assigning meaning to any of them.
Attributes and `cfg` conditions are audited for the supported source, and a
declaration shape whose compiled inventory cannot be established exhaustively
fails closed. The declaration must also be the crate's only one and must sit at
file level: an `ErrorKind` declared inside an inline module is refused, because
the file-level scan cannot bind it to the inventory the crate exports, and a
compiled file-level decoy beside it would otherwise let the count describe the
wrong enum. A condition on the module does not exempt it. The compiler decides
whether a conditional module is present, and a condition can hold, so refusing
only the unconditional shape would let a decoy pass behind a condition that is
true.

Two further shapes hide the same way and are refused rather than followed. Rust
substitutes the items a macro produces after parsing, so an item-level macro
invocation can declare the exported inventory while a decoy beside it is the
only declaration the parse shows; `include!` is the plausible form, because its
payload is a file the source walk does not read. The gate establishes an
expansion only for a macro the declaring file defines with `macro_rules!`,
whose transcription and call arguments it scans for the inventory's name, and
it refuses every other invocation, including imported macros and `include!`. A
definition counts only where it is in scope at the call: Rust resolves an
unqualified `macro_rules!` invocation against the definitions textually
preceding it, so an item list is read in source order and a later redefinition
does not describe an earlier call. The arguments are a second route into the
expansion, because an item-position parameter pastes them into the item list,
so the macro names the arguments invoke are resolved exactly as those in a
transcription are. That refusal applies to a macro a transcription invokes as
well as to one at item level: a locally defined wrapper can call `include!`
while its own transcription spells no `ErrorKind`, so trusting an unresolved
nested name would hide the same splice one level down. A nested name must
resolve to a transcription in the file or be a standard macro that expands only
to an expression, statement, or literal. A rendered name can carry `r#`,
because a raw identifier keeps its prefix, and Rust resolves `r#include` to
`include`; the prefix is therefore removed before the name is resolved, rather
than the invocation left unrecognized. Those standard names are consulted only
where nothing else in the module claims them: Rust lets a `macro_rules!`
definition shadow a prelude or `std` macro, so a local `assert_eq!` or
`compile_error!` is a splice of its own rather than the macro its name
suggests, and a `use` item binds the same way.
`use crate::error_inject as compile_error;` gives an imported body the name of
the diagnostic-only macro, so an inert name is trusted only where nothing that
reaches the call could have bound it. An explicit import is matched exactly,
including an `as` rename. A glob needs the crate's help: `use crate::…::*`,
`self` and `super` forms are judged against the macro and import names
collected from every file, with one exception — a segment that names a
crate-root `extern crate` alias reaches another crate, so its glob refuses
every unresolved name in the module, as does any other glob that may name an
external crate. A `#[macro_use]` module is a third route that needs no `use`
item at the call at all: the attribute imports every `macro_rules!` name its
target declares into the enclosing scope and the modules below it, so a crate
carrying one is trusted only for names it declares no macro of. A `cfg_attr`
can apply the attribute as well, directly or through a further `cfg_attr`, and
the compiler applies it before the import happens, so the attribute is resolved
recursively rather than by its immediate spelling. `#[macro_use] extern crate`
imports names from another crate entirely, so it refuses every unresolved name.
`compile_error!` is allowed where those conditions hold, because it produces no
item. Separately, a `mod` declaration whose file the walk cannot read is
refused: the walk reads regular `.rs` files only, so that a symlink alias is
not counted as a second declaration, which also means a declared module file
that is a symlink leaves the compiler loading source the walk never parses.
Each symlink control stages its link with a target relative to the link's own
directory and reads the link back before the walk runs, so the inventory it
hides is one the compiler would really load rather than a dangling name. A
condition does not exempt that check either, for the same reason it does not
exempt the declaration itself: the gate resolves the file before it sets a
conditional module aside. A conditional module is inspected rather than skipped
for the same reason. It cannot supply the count, but its body and its file are
still walked, because a condition that holds would compile them, and a
declaration inside it could name a module file the walk never reads. So neither
a conditional `mod error;` whose file is a symlink, nor a `mod` declaration
nested inside a conditional inline module, can hide an inventory behind a
condition that is true.

A third shape is not recoverable from the parse at all. An attribute path is
either one of the compiler's annotations or an invocation of a procedural
macro, and a macro receives the annotated item and returns the items that
replace it: `#[inject] mod error {}` parses as an empty module while the build
contains whatever the macro returned, and a derive macro appends its output to
the item's scope. A gate that must decide before publishing cannot expand one,
so it bounds every path it cannot bind to the compiler's own names. A
multi-segment path names a procedural macro or a tool attribute, and is
refused. A single identifier is trusted only when the compiler owns that name:
a macro of the same spelling makes the attribute ambiguous (`E0659`), so a
crate that compiles has already resolved every one-segment attribute path to
the compiler's meaning. `derive` is the compiler attribute whose arguments
reach a procedural macro, so its list is read and only the nine built-in
derives are trusted. `cfg_attr` applies its attributes when its condition
holds, so the audit recurses into it and judges the attributes it would apply.
The lists are closed: refusing a compiler attribute they omit costs one review,
while trusting a name the compiler does not own is the failure this bounds.

A derive name needs one resolution step more than an attribute path, because
the name alone does not decide what the compiler invokes. An explicit `use`
binding shadows the prelude's built-in derive, so
`use inventory_macros::Inject as Debug;` makes `#[derive(Debug)]` run the
imported procedural macro and append its output to the annotated item's scope.
A binding rooted at `std`, `core` or `alloc` cannot name a procedural derive,
because the standard library exports none, so the reviewed
`use std::fmt::Debug;` stays trusted; a module that rebinds the root itself,
through `mod std` or `extern crate … as std`, voids that exemption.

Every binding of the name decides the outcome, not only the last one written. A
type and a derive macro occupy different namespaces, so
`use inventory_macros::Inject as Debug;` and `use std::fmt::Debug as Debug;`
compile together in one module; the `std` root says nothing about the macro
namespace, which the procedural derive still owns. The audit therefore keeps
every root bound to a name and trusts it only when all of them are compiler
roots, in either source order.

The count is bound to a declaration rather than to the path a consumer
resolves, so every other way of giving the name `ErrorKind` to something the
walk does not count is refused: a renamed re-export such as
`pub use crate::real::ActualErrorKind as ErrorKind;`, a type alias such as
`pub type ErrorKind = crate::real::ActualErrorKind;`, and a struct, union,
trait or module declared under the name. A path is accepted only when its root
is one of this crate's modules, so an external
`pub use inventory_provider::ErrorKind;`, the same import renamed to itself,
and an external glob such as `pub use inventory_provider::*;` are refused as
well. The plain `pub use kind::ErrorKind;` names the declaration itself and
stays accepted.

One exception is reviewed rather than refused: the resolved source's own
`pub use anstyle::*;`. Its crate is a reviewed identity — name, version, source
and checksum, checked against `Cargo.lock` — and the gate refuses it if any
name it declares is `ErrorKind`, so the exception is bounded by the artefact a
reviewer accepted rather than by its spelling. A different or changed glob root
fails the gate until it is reviewed.

The count is the total declared variant count for that builder package, not
only the raisable variants; classification as translated or `DisplayOnly`
remains in `CLAP_ERROR_IDS`. The reviewed identity and its total are explicit
test data beside the matrix test, in
`ortho_config/tests/support/clap_reviewed.rs` and
`ortho_config/tests/support/clap_publication/identity.rs`; the
[developers' guide](developers-guide.md#the-pre-publication-clap-coverage-gate)
owns the operating procedure. As reviewed on 2026-11-09 the workspace resolves
`clap_builder` `4.6.7` from
`registry+https://github.com/rust-lang/crates.io-index` with checksum
`ec0797fb7aeb1406c84efac526901f7ec3ead2124f946b494e72879d4b54704d`, and that
`ErrorKind` declares seventeen variants; the test data, not this paragraph,
remains authoritative.

The publication test compares the parsed source count with the reviewed total,
and the matrix test compares the matrix length with it at compile time:

```rust
// In ortho_config's test suite.
const CLAP_ERROR_KIND_COUNT: usize = 17;
const_assert_eq!(CLAP_ERROR_IDS.len(), CLAP_ERROR_KIND_COUNT);
```

The two comparisons answer different questions. A new upstream variant changes
the parsed count, so the publication test fails until the total is reviewed and
updated. Once the total is updated, a matrix that omits the new variant, or
duplicates another to preserve its length, fails the const assertion or the
semantic inventory test. Neither comparison parses source on its own. A new
matrix entry points at a Fluent identifier for a raisable variant or marks the
variant `DisplayOnly` for a new display shape. Roadmap §11.2.1 references this
section rather than restating the mechanism.

**Limit of the guarantee.** The gate validates this repository's configured
publication graph only. A consumer that resolves a different `clap_builder`
receives no identity assurance from it, keeps the shipped matrix, and relies on
the §6.3 fallback for an unmapped kind. Consumers are not required to run the
gate, and no consumer build fails because of it.

### 6.2 Canonical mapping constant

The proposed matrix maps the supported `ErrorKind` variants to a small enum
that distinguishes translated entries from display-only ones:

```rust
/// Outcome the crate has registered for a clap `ErrorKind`.
#[non_exhaustive]
pub enum ClapErrorTranslation {
    /// The crate ships an en-US translation under this Fluent identifier
    /// and consumer overrides should target it.
    Translated(&'static str),
    /// clap renders the surface itself (help text, version text). The
    /// localization pipeline must not substitute a translated body.
    DisplayOnly,
}

pub const CLAP_ERROR_IDS: &[(clap::error::ErrorKind, ClapErrorTranslation)] = &[
    // 15 translated entries: InvalidValue → "clap-error-invalid-value", ...,
    //   DisplayHelpOnMissingArgumentOrSubcommand
    //       → "clap-error-missing-subcommand", ...
    // 2 display-only entries:
    //   (ErrorKind::DisplayHelp, ClapErrorTranslation::DisplayOnly),
    //   (ErrorKind::DisplayVersion, ClapErrorTranslation::DisplayOnly),
];
```

The constant lets consumers:

- iterate the matrix and produce coverage tests against their own
  catalogues, filtering with `matches!(translation, Translated(_))` to ignore
  display-only variants;
- validate that overrides cover every shipped translated identifier before
  release;
- generate translator briefs that list every translated identifier and its
  English source string.

A proposed `ClapErrorCoverage` builder consumes the matrix and inspects direct
catalogue coverage for translated entries. Report fallback-served messages and
unavailable inspection separately. A successful fallback-enabled `lookup` is
not evidence that the requested catalogue contains a valid translation.

#### 6.2.1 Contextual arguments

Each translated message is rendered with the context `clap` supplies for its
kind, plus two details `clap` keeps outside the context map. A value parser's
rejection reason is carried on the error's `std::error::Error::source`, so
`clap-error-value-validation` receives it as `reason`; without it the
translation would drop the reason the user needs and say only that a parser
declined the value. An `ArgumentConflict` distinguishes a repeated flag from a
collision between distinct arguments only by whether the offending argument is
also the prior one, so the extractor adds `prior` and sets `conflict_kind` to
`repeated` or `conflict`. The embedded messages select on that value, because a
single message blaming "another argument" would misdescribe a flag supplied
twice.

A Fluent pattern that references a variable the caller does not supply does not
format, so the consumer catalogue yields no message. The lookup then tries the
embedded catalogue, and only when no bundle produces a formatted message does
the caller take the §6.3 fallback to `clap`'s own text. Supplying arguments a
pattern does not reference is harmless, so an override written against the
earlier argument list, which uses only `$argument`, keeps formatting. The stock
fallback exists for the case where no bundle returns a formatted message: a
catalogue that needs a variable this runtime does not provide degrades to a
usable stock diagnostic rather than printing a half-formed sentence.

### 6.3 Observable fallback

The current Clap adapter emits a warning when it uses the original message. The
proposed reporter distinguishes missing values, formatting failure, and
successful fallback instead of inferring absence from string equality. A valid
translation may equal its source string or intentionally render empty text.

Reports carry stable identifiers and known locale/source metadata. Preserve
existing tracing defaults while adding injectable hooks; applications choose
buffering and output sinks. The core reporting contract ships without the
optional bridge. §9 and RFC 0004 R4 define the ownership boundary.

### 6.4 Preserve clap's rich context

The current `localize_clap_error_with_command` rebuilds a translated error with
`Error::raw`. It preserves the rendered tail but does not retain the original
internal context. The earlier proposal to insert `ContextKind::Custom` and call
`Error::format` cannot replace the main message: Clap 4.6.7's rich formatter
does not read that slot. RFC 0005 C1 cites the inspected upstream
implementation and the current adapter.

Task 11.2.2 must first demonstrate a supported strategy against the pinned Clap
API. It must preserve error kind, source/context, suggestions, usage, styling,
output stream, and exit code to the extent promised by the chosen public error
surface. Record an additive type or upstream requirement if the existing return
type cannot express that guarantee. Do not assert that context insertion alone
supplies it.

The desired path renders eagerly with the selected parse snapshot, without
thread-local state. Preserve option-specific validator reasons, explicitly
empty values, repeated context, and native non-Unicode input. Localize parser
and `FromArgMatches` errors exactly once. Missing or broken translations
preserve the original usable diagnostic. RFC 0005 C1 provides the acceptance
matrix and requires downstream workarounds to remain until equivalent behaviour
passes.

#### 6.4.1 Escape hatch: monomorphized formatter

For adopters who want clap to defer rendering (for example, a custom error
formatter that interleaves localization with structured logging), the proposal
reserves an advanced `LocalizedFormatter<L: Localizer + 'static>` option,
subject to the §6.4 capability decision. Its rendering strategy must follow the
mechanism demonstrated in 11.2.2; stock `RichFormatter` provides no hook that
accepts this localizer.

The proposed formatter is monomorphized over a concrete `Localizer + Default`
type, sidestepping clap's non-dyn-compatible `ErrorFormatter` trait. Adopters
who need a runtime-chosen localizer can use a thin newtype that reads from a
process-wide `OnceLock<Arc<dyn Localizer>>`. The crate does **not** ship a
thread-local-backed dynamic formatter: eager localization in §6.4 covers the
dynamic case, and the thread-local pattern has known async footguns (empty
thread-local after a parse helper drops mid-render).

The escape hatch remains optional work in 11.2.4. Any caller-provided global
state must obey §1.2; a `Default` implementation must not silently select a
different locale during deferred rendering. The default proposed adoption path
uses eager localization and an explicit snapshot.

## 7. Bridge with `i18n-embed`

The proposed `FluentEmbedLocalizer` accepts an already-loaded, application-owned
`FluentLanguageLoader` behind the optional `i18n-embed-bridge` feature.
Applications continue to own assets, negotiation, and loader lifetime. The
adapter exposes the existing `Localizer` boundary so CLI and library rendering
can reuse the same loaded resources. It does not replace Spycatcher's
domain-error mapping or custom identifier adapter.

Do not implement the bridge as an unqualified `has()` plus `get()` wrapper. In
`i18n-embed` 0.16.0, presence searches all loaded bundles, rendering follows
selected indices, an attribute-only message has no renderable value, and the
convenience formatter can log errors while returning partial output. Such a
wrapper cannot prove selected-catalogue coverage or native Fluent fallback
parity. RFC 0004 R4 cites the versioned source and defines the capability gate.

Before stabilizing the adapter, demonstrate selected-value lookup, formatting
failure reporting, typed arguments, ordered fallback, valid empty strings,
self-equal translations, and bidirectional isolation against shared fixtures.
Expose unsupported inspection honestly. If the dependency cannot supply a
required capability through its public API, defer it or seek an upstream seam
rather than declare unconditional parity.

`select_languages` returns a new loader with independent selection state but
shared mutable bundle configuration. Retained aliases can still mutate that
state. Configure bundles before publishing snapshots and either enforce a host
no-mutation contract or create independent owned state. `Arc` alone does not
freeze the loader, and a fresh `Arc` allocation does not prove snapshot
isolation. Exercise the supported mutation boundary in 11.4.2.

The bridge owns no loader-from-assets constructor. Native Fluent composition,
core reporting, and Netsuke/Weaver migration remain independent of it. The
adapter's ordinary Rust compilation checks supported API symbols; a separate
build-script symbol probe adds no semantic coverage.

## 8. Derive support

The shipped `OrthoConfig` derive emits identifiers for its own fields. That
route does not describe every parser: Netsuke and podbot separate CLI and
configuration types, theoremc mounts flattened globals, and Spycatcher retains
custom identifiers and interpolation arguments. RFC 0005 C2 requires a shared
mounted-command inventory and explicit mapping seam for those consumers.

Do not force parser-only types to acquire configuration loaders or
`Deserialize` bounds. Reuse the normalization and metadata traversal, and
coordinate any standalone derive extension with Phase 12.3.1. The requirement
is shared mechanics, not a mandated new derive name. Task 11.6.3 supplies the
runtime/custom-mapping path; 11.6.2 closes flattened identifier composition.

### 8.1 `OrthoConfigLocalization` trait

Identifier constants live on a dedicated trait, **not** on `OrthoConfigDocs`.
Adopters who never opt into the documentation IR (the spycatcher-harness shape
in §3) need identifiers without dragging in the docs surface:

```rust
pub trait OrthoConfigLocalization {
    /// The dotted catalogue base passed to `Command::with_base`.
    const LOCALIZATION_BASE: &'static str;
    /// Identifier for the command's `about` text.
    const ABOUT_ID: &'static str;
    /// Identifier for `long_about`.
    const LONG_ABOUT_ID: &'static str;
    /// Identifier for the override usage string.
    const USAGE_ID: &'static str;
    /// Identifier for `version`.
    const VERSION_ID: &'static str;
    /// Identifier for `long_version`.
    const LONG_VERSION_ID: &'static str;
    /// Identifier for `after_help`.
    const AFTER_HELP_ID: &'static str;
    /// Identifier for `after_long_help`.
    const AFTER_LONG_HELP_ID: &'static str;
    /// Named identifiers for every own argument, in declaration order.
    const ARG_IDS: &'static [ArgLocalizationIds];
}
```

`ArgLocalizationIds` contains the Clap argument name and its `help_id`,
`long_help_id`, and `value_name_id`. The `OrthoConfig` derive emits the trait
implementation and all of these constants. It normalizes dotted base and
argument segments using the §4.1 convention, then joins them with hyphens;
normalized argument-id collisions are compile-time errors.

The derive also emits the `OrthoConfigDocs` implementation. Its path-aware
methods delegate default metadata to the same identifier convention, starting
from `LOCALIZATION_BASE` and extending the accumulated path for nested
subcommands. Handwritten docs implementations retain the provided fallback;
this is generated delegation rather than a Rust blanket implementation.

### 8.2 Derive behaviour

The extended derive:

- Generates the localization identifier for each argument from the command
  path and the field's `id` (or, when absent, the raw Rust field name).
  `clap_derive` emits `Name::Derived(ident)` as `ident.unraw().to_string()` and
  only kebab-cases the long flag, so an underscored field keeps its underscore
  in the identifier. Identifiers are exposed as `OrthoConfigLocalization`
  associated constants so application code can refer to them without string
  concatenation.
- Recognizes `localized_default` but rejects it with a deferral diagnostic;
  embedding localized defaults remains planned work. Consequently,
  `embedded_default` is always `null` in emitted artefact entries.

- Emits a build-time artefact at `${OUT_DIR}/ortho-config/cli-identifiers.json`
  only when `ORTHO_CONFIG_EMIT_IDENTIFIERS=1` is set. The artefact lists each
  generated identifier and its source span, uses `path_scope: "standalone"`,
  and is capped at 1 MiB; larger trees split across files named
  `cli-identifiers.<n>.json` with an index file. It is a provisional
  declaration inventory, not an authoritative mounted command-tree inventory:
  path-aware compiled docs IR owns identifiers after command trees are mounted,
  and future tooling must join that IR with standalone artefact entries. Because
  `OUT_DIR` is package-scoped, concurrent compiler processes for one package
  serialize their whole fragment-write, merge, and publication sequence behind
  an exclusive `cli-identifiers.lock`.

The convention matches §4.1 exactly so identifiers generated by the derive,
emitted by `message_id_for`, and referenced in hand-authored FTL agree
byte-for-byte. The derive enforces collision detection at compile time (§4.1):
two fields whose identifiers normalize to the same value produce a
`compile_error!`. A regression test in the macros crate compares derive output
against `message_id_for` for a fixture command tree to lock the agreement.

The proposed mounted inventory joins those declarations with the actual Clap
command tree and caller-supplied mappings. It must preserve parser-only
arguments, flattened groups under their parent path, explicit identifiers,
conditional subcommands, and required interpolation contracts. Runtime and
release-help rendering must supply the same declared variables or use distinct
message contracts. In particular, define synopsis arguments before removing
Netsuke's current synopsis fallback. RFC 0005 C2 names the consumer fixtures.

### 8.3 Artefact-lock post-release diagnostics

The lock in §8.2 is cooperative and test-observable, so the suites that police
it assert that a released lock has become free again. A single probe answers
only "free" or "held", and a hold observed a moment after a correct release has
two very different causes: a descriptor this process leaked, or an unrelated
process — including a child that inherited the open file description across
`fork` — holding the same inode. The two call for opposite fixes, so the
assertion reports the holder alongside the failure.

Two assertions exist and the split is deliberate. `ensure_released` demands the
lock be free at the instant it is probed, and is the strict form the fork
diagnostic uses. `ensure_settles_free` re-probes within a bounded
`SETTLE_BUDGET` and is the form the gating suites use, because the description
a forking peer inherits is transient by construction. The operational detail
lives in the
[developers' guide](developers-guide.md#diagnosing-a-post-release-lock-hold).

For screen readers: The following sequence diagram traces a settling assertion
from the test that makes it, through repeated probes that end the wait as soon
as the lock settles, to the procfs evidence gathered only once the budget is
spent and the final re-probe that precedes a holder report.

```mermaid
sequenceDiagram
    participant Test
    participant Diagnostics
    participant Probe
    participant ProcLocks
    participant ProcessFDs

    Test->>Diagnostics: ensure_settles_free(root, expectation)
    Diagnostics->>Probe: probe_lock(root)
    alt lock is free
        Probe-->>Diagnostics: Free
        Diagnostics-->>Test: Ok
    else lock is held
        Probe-->>Diagnostics: Held(metadata)
        Diagnostics->>Probe: probe_lock(root) every SETTLE_INTERVAL
        alt lock settles before SETTLE_BUDGET
            Probe-->>Diagnostics: Free
            Diagnostics-->>Test: Ok
        else lock remains held
            Probe-->>Diagnostics: Held(metadata)
            Diagnostics->>ProcLocks: read_records()
            ProcLocks-->>Diagnostics: matching lock records
            Diagnostics->>ProcessFDs: inspect_holder(pid, device, inode)
            ProcessFDs-->>Diagnostics: process and descriptor evidence
            Diagnostics->>Probe: probe_lock(root) after RECHECK_DELAY
            Diagnostics-->>Test: report_hold(root, expectation, metadata)
        end
    end
```

_Figure 1: A settling post-release assertion, from probe to holder report._

For screen readers: The following flowchart contrasts the strict and settling
assertions and shows how a forking peer makes a correctly released lock read as
held until the child reaches `exec`.

```mermaid
flowchart TD
    A[Lock released by test] --> B{Post-release assertion}
    B -->|Strict diagnostic| C[ensure_released]
    C --> D{Free immediately?}
    D -->|Yes| E[Pass]
    D -->|No| F[Fail with holder report]
    B -->|Gating assertion| G[ensure_settles_free]
    G --> H{Free within SETTLE_BUDGET?}
    H -->|Yes| E
    H -->|No| F
    I[Forking peer] --> J[Child inherits flock open file description]
    J --> K[Transient held observation until exec]
    K --> G
```

_Figure 2: Strict versus settling post-release assertions._

## 9. Translator diagnostics

`FormattingIssueReporter` reports Fluent formatting failures today. The proposed
`MissingTranslationReporter` adds evidence for requested values that are
absent, incomplete, or served by fallback. Keep those outcomes distinct and
record the actual source when known; unknown provider metadata remains unknown.

The runtime event belongs in `ortho_l10n` and must not carry a Clap dependency.
The `ortho_config` adapter can attach `ErrorKind` and command-metadata origins
at its boundary. Settle the additive event shape during 11.2.3; the previous
single `TranslationOrigin` sketch with a Clap enum inside runtime reporting
would violate ADR-0015.

Wire native Fluent and Clap reporting first. The optional bridge participates
when it can supply the required evidence. Task 11.6.1 adds bounded,
deterministic aggregation for `cargo-orthohelp` under
`target/orthohelp/missing-translations/<locale>.json`. Applications own logging
subscribers, severity, buffering, and output routing. A reporter must not
contaminate a consumer's machine-readable stream or capture arbitrary argument
values. RFC 0004 R4 and RFC 0005 C3 define the contracts.

## 10. Compatibility

Phase 11.1's command, parser, and own-field identifier helpers are implemented.
`localize_clap_error_with_command` remains a public, non-deprecated function in
the reviewed baseline; the earlier proposed 0.9 deprecation and 0.10 removal
did not occur. Future error-adapter work must make a separate compatibility and
release decision based on the supported replacement.

Preserve existing message identifiers and non-English consumer overrides when
widening library English defaults. Keep the shared identifier convention and
nominal runtime re-exports. Declaration artefacts remain opt-in behind
`ORTHO_CONFIG_EMIT_IDENTIFIERS=1`; `localized_default` remains rejected as
unimplemented until 11.5.1.

Netsuke and Weaver can adopt native composition and lifecycle slices before the
example, embedded defaults, or bridge work completes. Preserve their
application policy and remove each wrapper only after its acceptance cases
pass. Spycatcher's existing compatibility traversal and library-error mapping
serve different purposes from the loader bridge. podbot and theoremc examples
must distinguish current integration from prospective translation work. RFC
0004 §5 and RFC 0005 §5 govern those migrations.

## 11. Interaction with `cargo-orthohelp`

The proposed translator commands consume an authoritative mounted inventory,
explicit application/library message contracts, and available standalone source
provenance:

- `cargo orthohelp i18n list-ids` emits human, JSON, and Fluent stub formats.
  Include custom identifiers and required interpolation contracts. Generated
  stubs must parse and carry an explicit incomplete marker; a placeholder never
  counts as a completed translation.
- `cargo orthohelp i18n coverage --locale <tag>` inspects the named catalogue
  directly. Report required entries, valid direct translations, incomplete
  entries, and fallback-served entries separately. Unknown inspection and an
  unavailable catalogue are explicit outcomes. Define the empty-inventory and
  threshold behaviour before implementation.

Task 11.5.3 adds strict syntax, duplicate, normalized-collision, message/term
reference, variable-contract, missing/orphan, and locale-registry checks. Match
Netsuke's registry and release metadata, including order where declared
significant, while replacing its subset scanner with complete Fluent parsing.
Aggregate independent findings deterministically and fail on unreadable inputs.
Preserve numeric argument types, actual plural selection, and representative
right-to-left isolation cases. RFC 0005 C3-C4 supplies the acceptance matrix.

Both commands honour the agent-context output contracts in
[agent-native-cli-design.md](agent-native-cli-design.md) §6.2. Runtime reports
complement structural audit; successful fallback rendering never establishes
direct translation coverage.

Declared renderer metadata (ADR-0016) draws a boundary this surface must
respect. A `renderer(...)` group classifies each output field as `localized` or
`non_localized`, and that classification is protocol data: it tells a consumer
which values may change with the human language and which are machine-readable
identifiers. Localization therefore never rewrites the renderer block,
translates its policy tokens, or renames a declared field id. Per-locale
artefacts carry the block verbatim, so the same declaration appears in every
locale while only the human-facing prose around it changes. A translator
working through a Fluent catalogue is translating text the block _describes_,
never the block itself.

## 12. Failure modes and risks

- **Dependency drift:** verify the supported Clap variant set and bridge
  capabilities against their resolved source. Unknown kinds preserve the
  original error. A workspace gate does not prove every downstream resolution.
- **Unfinished startup:** distinguish a missed lifecycle transition from help,
  version, or another terminal outcome. Exposed boot snapshots may be cloned;
  typestate does not prohibit their retention.
- **Shared loader mutation:** a selected loader may share bundle state with
  aliases. Establish host obligations or independent state before promising
  concurrent snapshot isolation.
- **Fallback-masked gaps:** source text, intentional empty values, and partial
  formatting output can all defeat string-based presence heuristics. Audit the
  direct catalogue and declared variables independently of runtime fallback.
- **Metadata drift:** standalone declarations can omit mounted paths,
  parser-only fields, flattened groups, or custom identifiers. Compare the
  joined inventory with real runtime lookups and generated help in both
  directions, with explicit exclusions.
- **Diagnostic corruption:** stringifying counts changes plural selection;
  replacing validator reasons loses specificity; translating technical tokens
  changes parser or machine contracts. RFC 0005's fixtures reject each case.
- **Scope growth:** application policy, product translations, global storage,
  hot reload, and domain-error mapping remain downstream responsibilities.
  Native runtime work must not acquire optional bridge or configuration
  dependencies through reporting types.

## 13. Open questions

1. Which minimal additive representation carries full requested preference,
   effective catalogue selection, and per-lookup provenance while preserving
   the existing `Localizer` trait and third-party implementations?
2. Which factory and terminal-completion APIs express selected localizers and
   bounded construction failure without claiming that typestate freezes every
   `Arc` clone?
3. Which supported Clap strategy preserves the required structured context and
   formatting, and does it require an additive error type or upstream API?
4. Which `i18n-embed` capabilities satisfy the native runtime contracts through
   public APIs, and which require explicit limitations or upstream work?
5. Which inventory/report envelope, application-message input, incomplete
   marker, and variable-contract exception policy make direct coverage
   reproducible across runtime and documentation renderers?

Resolve each question in its owning roadmap task before stabilizing that API.
RFC 0004 §6 and RFC 0005 §6 name the decision gates. Independent native Fluent
work and already-shipped helpers remain usable while those decisions proceed.
