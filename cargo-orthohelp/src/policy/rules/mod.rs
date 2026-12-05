//! Policy rules evaluated by `cargo-orthohelp` agent-native checks.

pub mod behaviour;
pub mod output;
pub mod vocabulary;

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
