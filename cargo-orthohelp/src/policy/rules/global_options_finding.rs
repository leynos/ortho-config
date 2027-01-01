//! Diagnostic construction for the global option rules.
//!
//! The rule decides *whether* an input is a finding and what kind it is; this
//! module turns that decision into the message and the machine-readable
//! replacement. Splitting them keeps the rule's decision readable and puts the
//! three message templates beside each other, where their differences are
//! visible.
//!
//! The builder deliberately never receives the declared values: design §5 says
//! a finding must not echo a supplied value, and the type signature is what
//! keeps that true rather than a review note.

use crate::policy::config::rule_levels::{GLOBAL_OPTIONS_NEAR_MISS, GLOBAL_OPTIONS_VALUE};
use crate::policy::vocabulary::global_options::{GlobalOptionConcept, replacement_hint};
use crate::policy::{PolicyResult, PolicySeverity};

/// Stable rule identifier for a legacy or improvised glossary spelling.
pub(super) const NEAR_MISS_RULE_ID: &str = GLOBAL_OPTIONS_NEAR_MISS;

/// Machine-readable code emitted by [`NEAR_MISS_RULE_ID`].
pub(super) const NEAR_MISS_CODE: &str = "global_option_near_miss";

/// Stable rule identifier for a boolean policy option.
pub(super) const VALUE_RULE_ID: &str = GLOBAL_OPTIONS_VALUE;

/// Machine-readable code emitted by [`VALUE_RULE_ID`].
pub(super) const VALUE_CODE: &str = "global_option_value";

/// Why one input is a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Violation {
    /// A legacy or improvised spelling of `concept`.
    NearMiss {
        /// The concept the spelling is a near miss for.
        concept: &'static GlobalOptionConcept,
        /// Whether the message must say other declared values may remain.
        ///
        /// True for a structured-output spelling that is not declared
        /// boolean: the author is told to expose `--json`, not to delete a
        /// domain format that legitimately lives beside it.
        keeps_values: bool,
    },
    /// A concept with a three-valued policy declared as a boolean.
    BooleanPolicy(&'static GlobalOptionConcept),
}

/// Builds one finding from the path, the spelling, and the violation.
///
/// The function deliberately does not receive the declared values: the message
/// must never echo them (design §5), and the type signature is what keeps that
/// true rather than a review note.
pub(super) fn finding(
    path: &[String],
    name: &str,
    violation: Violation,
    severity: PolicySeverity,
) -> PolicyResult {
    let rendered_path = path.join(" ");
    match violation {
        Violation::NearMiss {
            concept,
            keeps_values,
        } => {
            let message = if keeps_values {
                format!(
                    "command `{rendered_path}` declares `--{name}`, a near miss for the structured-output option; expose `--json` (other `--{name}` values may remain if declared)"
                )
            } else {
                format!(
                    "command `{rendered_path}` declares `--{name}`, a near miss for the {} option; use `{}`",
                    concept.concept,
                    replacement_hint(concept)
                )
            };
            PolicyResult::new(NEAR_MISS_RULE_ID, NEAR_MISS_CODE, severity, message)
                .with_replacement(replacement_hint(concept))
        }
        Violation::BooleanPolicy(concept) => PolicyResult::new(
            VALUE_RULE_ID,
            VALUE_CODE,
            severity,
            format!(
                "command `{rendered_path}` declares `--{name}` as a boolean; use `{}`",
                replacement_hint(concept)
            ),
        )
        .with_replacement(replacement_hint(concept)),
    }
}
