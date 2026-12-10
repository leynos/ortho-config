//! Rejects a clap command name that is not a string literal.

use ortho_config::{OrthoConfig, OrthoConfigSubcommandDocs};

const NAME: &str = "run";

#[derive(clap::Subcommand, OrthoConfigSubcommandDocs)]
enum Commands {
    #[command(name = NAME)]
    Run(Payload),
}

#[derive(clap::Args, serde::Deserialize, serde::Serialize, OrthoConfig)]
struct Payload {
    #[arg(long)]
    value: Option<String>,
}

fn main() {}
