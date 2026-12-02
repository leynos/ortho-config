//! Rejects a clap argument id that is not a string literal.
//!
//! The generated loader parser must look the argument up in `ArgMatches` by
//! the same id, so a value the derive cannot read is a compile-time error.

use ortho_config::OrthoConfig;

const ARG_ID: &str = "host";

#[derive(clap::Parser, serde::Deserialize, serde::Serialize, OrthoConfig)]
struct NonLiteralId {
    #[arg(id = ARG_ID, long)]
    host: Option<String>,
}

fn main() {}
