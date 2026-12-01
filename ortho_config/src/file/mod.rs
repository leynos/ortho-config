//! Helpers for reading configuration files into Figment.

mod error;
mod extends;
// The UTF-8 directory helpers serve only the YAML provider: the chain loader
// reads natively so a non-Unicode path is never replaced by its lossy
// spelling. Gating the module keeps it from being dead code in a build
// without that feature.
#[cfg(feature = "yaml")]
mod helpers;
mod loader;
mod parser;
mod path;
#[cfg(feature = "yaml")]
mod yaml;

pub use loader::{FileLayerChain, load_config_file, load_config_file_as_chain};
pub(crate) use loader::{load_config_file_as_chain_native, to_utf8_path};
pub use path::canonicalise;
#[cfg(feature = "yaml")]
pub use yaml::SaphyrYaml;

#[cfg(test)]
mod tests;
