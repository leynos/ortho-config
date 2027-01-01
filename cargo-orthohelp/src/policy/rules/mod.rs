//! Policy rules evaluated by `cargo-orthohelp` agent-native checks.

use crate::policy::{PolicyMode, PolicySeverity};

pub mod behaviour;

pub mod exit_codes;

pub mod global_options;

pub mod output;

mod global_options_finding;

/// Projects the enforcement mode onto the severity of one finding.
///
/// `off` never reaches a finding, because every rule returns an empty report in
/// that mode; mapping it to `deny` keeps the function total without inventing a
/// severity the report would then have to explain. The two enforcing modes map
/// to themselves.
pub(super) const fn severity_for(mode: PolicyMode) -> PolicySeverity {
    match mode {
        PolicyMode::Warn => PolicySeverity::Warn,
        _ => PolicySeverity::Deny,
    }
}

#[cfg(test)]
mod global_options_control_exception_tests;

#[cfg(test)]
mod global_options_control_tests;

#[cfg(test)]
mod global_options_controls;

#[cfg(test)]
mod global_options_edge_tests;

#[cfg(test)]
mod global_options_exception_checks;

#[cfg(test)]
mod global_options_generators;

#[cfg(test)]
mod global_options_named_tests;

#[cfg(test)]
mod global_options_oracle;

#[cfg(test)]
mod global_options_property_checks;

#[cfg(test)]
mod global_options_proptests;

#[cfg(test)]
mod global_options_reachability_tests;

#[cfg(test)]
mod global_options_report_tests;

#[cfg(test)]
mod global_options_tests;

pub mod vocabulary;

#[cfg(test)]
mod exit_codes_proptests;

#[cfg(test)]
mod exit_codes_proptests_support;

#[cfg(test)]
mod exit_codes_shape_tests;

#[cfg(test)]
mod exit_codes_snapshot_tests;

#[cfg(test)]
mod exit_codes_tests;

#[cfg(test)]
mod output_proptests;

#[cfg(test)]
mod output_tests;

#[cfg(test)]
mod output_tie_tests;

#[cfg(test)]
mod proptests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod vocabulary_cases;

#[cfg(test)]
mod vocabulary_controls;

#[cfg(test)]
mod vocabulary_models;

#[cfg(test)]
mod vocabulary_proptests;

#[cfg(test)]
mod vocabulary_tests;

#[cfg(test)]
mod rule_levels_column_tests;

#[cfg(test)]
mod rule_levels_proptests;

#[cfg(test)]
mod rule_levels_tests;

#[cfg(test)]
mod rule_levels_witnesses;
