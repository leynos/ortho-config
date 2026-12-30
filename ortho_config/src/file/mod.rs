//! Helpers for reading configuration files into Figment.

mod error;
mod extends;
// The UTF-8 directory helpers serve only the YAML provider: the loader reads
// natively so a non-Unicode path is never replaced by its lossy spelling.
// Gating the module keeps it from being dead code in a build without that
// feature, which the default-feature doc build denies.
#[cfg(feature = "yaml")]
mod helpers;
mod io;
mod loader;
mod parser;
mod path;
#[cfg(feature = "yaml")]
mod yaml;

pub use io::MAX_CONFIG_FILE_BYTES;
pub use loader::{FileLayerChain, MAX_EXTENDS_DEPTH, load_config_file, load_config_file_as_chain};
pub(crate) use loader::{load_config_file_as_chain_native, to_utf8_path};
pub use path::canonicalise;
#[cfg(feature = "yaml")]
pub use yaml::SaphyrYaml;

#[cfg(test)]
mod tests;
