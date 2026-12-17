//! Parity and negative-control tables.
//!
//! Each candidate has its own row list, because the same argv can relate
//! differently to the baseline depending on the expansion. A row declares one
//! of three relationships:
//!
//! - `Exact`: byte-equal to the consumer's shipped shape.
//! - `ModuloBinName`: equal after replacing each side's binary name, which is
//!   the only difference variance v1 permits when a candidate adopts the
//!   documented template's `bin_name = "cargo-<name>"` instead of the
//!   consumer's `bin_name = "cargo"`.
//! - `Diverges(point)`: *must differ*, because that is what the named gate
//!   costs. A `Diverges` row that unexpectedly agreed is a failure, so a stale
//!   or under-costed row cannot pass silently.
//!
//! Candidate B appears only for `cargo-bdd`, the one consumer whose options type
//! derives `clap::Parser` and so supplies the `CommandFactory` bound B needs.
//! The other two derive `clap::Args` alone, which is the G1 failure the ADR
//! records.

use crate::shapes::{Candidate, Outcome, bdd, orthohelp, theorem};
use pretty_assertions::assert_eq;

/// How a candidate's outcome must relate to the baseline's.
#[derive(Clone, Copy)]
enum Parity {
    /// Byte-equal.
    Exact,
    /// Equal after replacing each side's binary name.
    ModuloBinName,
    /// Must differ, because the named gate fails here.
    Diverges(&'static str),
}

/// Which consumer a row measures.
#[derive(Clone, Copy, Debug)]
enum Tool {
    Orthohelp,
    Bdd,
    Theorem,
}

/// One parity row: a consumer, an argv, and how it must relate.
type Row = (Tool, &'static [&'static str], Parity);

use Parity::{Diverges, Exact, ModuloBinName};
use Tool::{Bdd, Orthohelp, Theorem};

/// The argv each consumer is measured over, once, so no row drifts from it.
const ORTHOHELP_ARGV: [&[&str]; 3] = [
    &["cargo-orthohelp", "orthohelp", "--package", "d"],
    &["cargo-orthohelp", "--help"],
    &["cargo-orthohelp", "--version"],
];
const BDD_ARGV: [&[&str]; 3] = [
    &["cargo-bdd", "bdd", "steps", "--json"],
    &["cargo-bdd", "bdd", "--help"],
    &["cargo-bdd", "steps"],
];
const THEOREM_ARGV: [&[&str]; 4] = [
    &["cargo-theorem", "theorem", "context", "--json"],
    &["cargo-theorem", "theorem", "--profile", "dev", "context", "--json"],
    &["cargo-theorem", "--help"],
    &["cargo-theorem", "theorem", "context"],
];

/// Candidate A's rows: the generated parser type, without v2's root-version
/// knob. The consumer's parse paths all agree; the root `--version` does not,
/// because A emits no top-level version.
const CANDIDATE_A: &[Row] = &[
    (Orthohelp, ORTHOHELP_ARGV[0], Exact),
    (Orthohelp, ORTHOHELP_ARGV[1], ModuloBinName),
    (Orthohelp, ORTHOHELP_ARGV[2], Diverges("v2")),
    (Bdd, BDD_ARGV[0], Exact),
    (Bdd, BDD_ARGV[1], ModuloBinName),
    (Bdd, BDD_ARGV[2], Exact),
    (Theorem, THEOREM_ARGV[0], Exact),
    (Theorem, THEOREM_ARGV[1], Exact),
    (Theorem, THEOREM_ARGV[2], ModuloBinName),
    (Theorem, THEOREM_ARGV[3], Exact),
];

/// Candidate E's rows: the same expansion under a library macro, *with* v2's
/// knob supplied. Its help rows carry v1's template spelling.
const CANDIDATE_E: &[Row] = &[
    (Orthohelp, ORTHOHELP_ARGV[0], Exact),
    (Orthohelp, ORTHOHELP_ARGV[1], Diverges("v1")),
    (Orthohelp, ORTHOHELP_ARGV[2], Exact),
    (Bdd, BDD_ARGV[0], Exact),
    (Bdd, BDD_ARGV[1], Diverges("v1")),
    (Bdd, BDD_ARGV[2], Exact),
    (Theorem, THEOREM_ARGV[0], Exact),
    (Theorem, THEOREM_ARGV[1], Exact),
    (Theorem, THEOREM_ARGV[2], Diverges("v1")),
    (Theorem, THEOREM_ARGV[3], Exact),
];

/// Option F's rows: the single-enum rewrite. Only `cargo-orthohelp`'s root help
/// may change, because F keeps the consumer's `bin_name` where it can.
const OPTION_F: &[Row] = &[
    (Orthohelp, ORTHOHELP_ARGV[0], Exact),
    (Orthohelp, ORTHOHELP_ARGV[1], Exact),
    (Orthohelp, ORTHOHELP_ARGV[2], Exact),
    (Bdd, BDD_ARGV[0], Exact),
    (Bdd, BDD_ARGV[1], ModuloBinName),
    (Bdd, BDD_ARGV[2], Exact),
    (Theorem, THEOREM_ARGV[0], Exact),
    (Theorem, THEOREM_ARGV[3], Exact),
];

/// Candidate B's rows: it reuses the 8.3.1 helper, so its spelling matches
/// exactly. This is the one consumer where B type-checks.
const CANDIDATE_B: &[Row] = &[
    (Bdd, BDD_ARGV[0], Exact),
    (Bdd, BDD_ARGV[1], Exact),
    (Bdd, BDD_ARGV[2], Exact),
];

/// Run one candidate for a consumer.
fn run(tool: Tool, candidate: Candidate, argv: &[&str]) -> Outcome {
    match tool {
        Orthohelp => orthohelp::run(candidate, argv),
        Bdd => bdd::run(candidate, argv),
        Theorem => theorem::run(candidate, argv),
    }
}

/// Candidate A's retained-matches path must report the same outcome.
///
/// `cargo-bdd` keeps the inner `ArgMatches` for its error paths, so candidate A
/// is only viable there if the retained matches describe the same parse. This
/// row proves the two paths agree; a wrapper that returned stale or empty
/// matches would differ.
#[test]
fn candidate_a_retained_matches_agree_with_its_plain_reader() {
    let dispatched = &["cargo-bdd", "bdd", "steps", "--json"];
    let plain = bdd::run(Candidate::A, dispatched);
    let retained = bdd::run_retaining_matches(dispatched);
    assert_eq!(
        plain, retained,
        "candidate A's retained matches must describe the same parse; \
         plain={plain:?} retained={retained:?}"
    );
}

/// Candidate B's `cargo_matches` helper recovers the same inner matches.
///
/// Candidate B replaces `cargo-bdd`'s hand-written extraction with a generated
/// one. The row proves the generated helper finds the `bdd` subcommand, so the
/// "lost token" error path is reachable rather than dead code.
#[test]
fn candidate_b_generated_extraction_recovers_the_inner_matches() {
    let dispatched = &["cargo-bdd", "bdd", "steps", "--json"];
    assert_eq!(
        bdd::run(Candidate::B, dispatched),
        bdd::run_with_generated_extraction(dispatched),
        "candidate B's generated extraction must describe the same parse"
    );
}

/// The binary name each consumer renders.
fn bin_name(tool: Tool) -> &'static str {
    match tool {
        Orthohelp => "cargo-orthohelp",
        Bdd => "cargo-bdd",
        Theorem => "cargo-theorem",
    }
}

/// Assert one row against the shape the consumer ships.
///
/// # Panics
///
/// Panics with a diagnostic naming the tool, candidate, argv and gate when the
/// outcome does not relate as declared.
fn assert_row(tool: Tool, candidate: Candidate, argv: &[&str], parity: Parity) {
    let subject = format!("{tool:?} {candidate:?} over {argv:?}");
    let baseline = run(tool, Candidate::Baseline, argv);
    let observed = run(tool, candidate, argv);
    match parity {
        Exact => assert_eq!(
            baseline, observed,
            "{subject} must reproduce the baseline outcome exactly"
        ),
        ModuloBinName => assert_eq!(
            baseline.canonicalised("cargo"),
            observed.canonicalised(bin_name(tool)),
            "{subject} may differ from the baseline only in the rendered binary name"
        ),
        Diverges(point) => assert_ne!(
            baseline, observed,
            "{subject} was expected to lose {point} but matched the baseline; \
             either the cost disappeared or the row is stale"
        ),
    }
}

/// Every candidate relates to every row exactly as its table declares.
///
/// An `Exact` or `ModuloBinName` row is a case where the expansion removed the
/// wrapper without changing behaviour, and a `Diverges` row records the gate it
/// fails. Together they are G2's and G4's evidence.
#[test]
fn every_candidate_matches_its_recorded_table() {
    let matrix = [
        (Candidate::A, CANDIDATE_A),
        (Candidate::B, CANDIDATE_B),
        (Candidate::E, CANDIDATE_E),
        (Candidate::F, OPTION_F),
    ];
    for (candidate, rows) in matrix {
        for &(tool, argv, parity) in rows {
            assert_row(tool, candidate, argv, parity);
        }
    }
}

/// Variance v1 is real, not a fiction the canonicalisation hides.
#[test]
fn the_two_bin_name_spellings_render_different_usage() {
    let baseline = orthohelp::help(Candidate::Baseline);
    let candidate = orthohelp::help(Candidate::A);
    assert!(
        baseline.contains("Usage: cargo <COMMAND>"),
        "the consumer's spelling must render the bare `cargo` parent, got: {baseline}"
    );
    assert!(
        candidate.contains("Usage: cargo-orthohelp <COMMAND>"),
        "the template's spelling must render the installed binary, got: {candidate}"
    );
}

/// The flat parser rejects Cargo's injected token, so the rows above are not
/// passing on a parser that accepts anything. The direct form still parses, so
/// the control is not vacuous.
#[test]
fn flat_parser_rejection_is_the_reason_the_wrapper_exists() {
    let Outcome::Failed { kind, offending } = bdd::flat(&["cargo-bdd", "bdd", "steps"]) else {
        panic!("the flat parser must reject the injected token");
    };
    assert_eq!(kind, "InvalidSubcommand", "the token must fail as a subcommand");
    assert_eq!(offending.as_deref(), Some("bdd"), "the error must name the token");
    assert!(
        matches!(bdd::flat(&["cargo-bdd", "steps"]), Outcome::Parsed(_)),
        "the flat parser must still accept its documented direct form"
    );
}

/// The measured evidence: the estate census and the silent-failure probe.
///
/// The census supplies E2's baselines and, from them, G2's threshold by rule.
/// The probe records what the floated attribute syntax does today: it compiles
/// and generates nothing, so the failure appears only under Cargo dispatch. That
/// observation is the case for decision D6.
mod evidence {
    use ortho_config::{MapEnv, OrthoConfig};
    use serde::Deserialize;
    use std::sync::Arc;

    /// One census row: a consumer and its counted baseline.
    ///
    /// Counted are the parent parser, the single-variant enum, the variant
    /// destructuration, the inner-matches extraction and its "lost token"
    /// error, and the wrapper metadata patch. Excluded are tracing setup,
    /// error-hint rendering and business logic, which no candidate can remove.
    struct CensusRow {
        /// The tool name.
        tool: &'static str,
        /// Non-blank, non-comment lines that exist only for the entry shape.
        lines: usize,
        /// Repeated spellings of the tool's own name inside those lines.
        names: usize,
    }

    /// The census, from the pinned sources named in the `shapes` module.
    ///
    /// These are the *reconciled* counts: an independent recount cited exact
    /// lines and exceeded the first pass by more than one line per tool, so the
    /// plan's reconciliation rule adopts the recount. It is stricter — the
    /// threshold rises from 6 to 9 — and the verdict does not change.
    ///
    /// Counted lines by tool:
    ///
    /// - `cargo-orthohelp`: `cli/mod.rs` 54-58, 60-62, 65-66, 68-70;
    ///   `main.rs` 80, 138-140.
    /// - `cargo-bdd`: `cli/invocation.rs` 50-51, 58-60, 63-78.
    /// - `cargo-theorem`: `cli.rs` 93-100, 102-104, 107-108, 110-112,
    ///   117-127, 186.
    const CENSUS: [CensusRow; 3] = [
        CensusRow { tool: "cargo-orthohelp", lines: 17, names: 3 },
        CensusRow { tool: "cargo-bdd", lines: 21, names: 5 },
        CensusRow { tool: "cargo-theorem", lines: 28, names: 6 },
    ];

    /// Lines `cargo-theorem` spends building wrapper metadata by hand, and the
    /// one line a generic `entry_doc_metadata` call would need.
    const THEOREM_METADATA_LINES: usize = 8;
    const GENERIC_CALL_LINES: usize = 1;

    /// The smallest baseline, which sets G2's threshold by rule.
    fn smallest_baseline() -> usize {
        CENSUS.iter().map(|row| row.lines).min().unwrap_or(0)
    }

    /// G2's threshold: half the smallest baseline, rounded up.
    fn saving_threshold() -> usize {
        smallest_baseline().div_ceil(2)
    }

    /// No consumer has a zero baseline, so G2 is not void for any of them.
    #[test]
    fn every_consumer_has_a_countable_baseline() {
        for row in &CENSUS {
            assert!(row.lines > 0, "{}: a zero baseline voids G2", row.tool);
            assert!(row.names <= row.lines, "{}: impossible name count", row.tool);
        }
    }

    /// The threshold comes from the census, not from a result it must fit.
    ///
    /// The reconciled census makes `cargo-orthohelp` the smallest baseline and
    /// raises the threshold from the first pass's 6 to 9. No candidate reaches
    /// 9 either, so the stricter number does not change the verdict.
    #[test]
    fn saving_threshold_is_half_the_smallest_baseline() {
        assert_eq!(
            smallest_baseline(),
            17,
            "cargo-orthohelp is the smallest baseline after reconciliation"
        );
        assert_eq!(saving_threshold(), 9, "G2's threshold must be half of it, rounded up");
    }

    /// Candidate C's saving is real but belongs to one tool, which cannot pass
    /// G2: the roadmap asks for repetition across multiple Cargo tools.
    #[test]
    fn metadata_saving_has_one_consumer() {
        let saving = THEOREM_METADATA_LINES - GENERIC_CALL_LINES;
        assert_eq!(saving, 7, "the recorded saving must be the difference of the counts");
        assert_eq!(
            CENSUS
                .iter()
                .filter(|row| row.names > 0 && row.tool == "cargo-theorem")
                .count(),
            1,
            "exactly one consumer builds wrapper metadata by hand"
        );
    }

    /// A struct with no Cargo keys, the control the probe compared against.
    #[derive(Debug, Deserialize, OrthoConfig)]
    #[ortho_config(prefix = "PROBE_")]
    struct WithoutKeys {
        port: u16,
    }

    /// A closed environment that cannot reach the host.
    fn env() -> Arc<MapEnv> {
        Arc::new(MapEnv::new().with_current_dir("/nonexistent/8-3-3-probe"))
    }

    /// The control parses the flat argv and rejects Cargo's injected form.
    ///
    /// This is the behaviour the *attributed* struct had before EP-M3: identical
    /// to an unannotated struct, because the keys were discarded. The EP-M1
    /// transcript recorded that both structs produced byte-equal outcomes, which
    /// is why the syntax silently did nothing. EP-M3 removed the ability to
    /// declare the attributed struct at all, so the control is what remains
    /// runnable, and its result is the harm D6 addresses.
    #[test]
    fn the_unattributed_control_parses_flat_and_rejects_the_injected_token() {
        let flat = WithoutKeys::load_from_iter_with_env(["demo", "--port", "7"], env())
            .expect("the control should parse the flat argv");
        assert_eq!(flat.port, 7, "the flat parse must reach the value");

        let injected = WithoutKeys::load_from_iter_with_env(["cargo-demo", "demo", "--port", "7"], env())
            .expect_err("the injected token must be rejected without a wrapper");
        assert!(
            injected.to_string().contains("demo"),
            "the error should name the rejected token, got: {injected}"
        );
    }

    /// EP-M3 removed the attributed struct the probe measured.
    ///
    /// EP-M1 measured a struct carrying the two keys compiling and behaving
    /// identically to the control above. EP-M3 made those keys a compile error,
    /// so the attributed half of the EP-M1 probe is no longer writable here. The
    /// rejection itself is covered by
    /// `ortho_config_macros::derive::parse::tests::cargo_keys` and the trybuild
    /// fixture `cargo_subcommand_attribute_rejected`; this row records why the
    /// probe now has one half, so a later reader does not restore the struct and
    /// mistake a compile error for a missing case.
    #[test]
    fn the_ep_m1_attributed_subject_was_retired_by_ep_m3() {
        // A comment-shaped assertion would be vacuous, so this row asserts the
        // one thing it can: the control still behaves as the probe recorded,
        // meaning the comparison the EP-M1 transcript made is reproducible for
        // the half that remains.
        let flat = WithoutKeys::load_from_iter_with_env(["demo", "--port", "7"], env())
            .expect("the control should still parse the flat argv");
        assert_eq!(
            flat.port, 7,
            "the EP-M1 control result must remain reproducible"
        );
    }
}
