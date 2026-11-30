//! Rejects a clap command name without a value.

use ortho_config::{OrthoConfig, OrthoConfigSubcommandDocs};

#[derive(clap::Subcommand, OrthoConfigSubcommandDocs)]
enum Commands {
    #[command(name)]
    Run(Payload),
}

#[derive(clap::Args, serde::Deserialize, serde::Serialize, OrthoConfig)]
struct Payload {
    #[arg(long)]
    value: Option<String>,
}

fn main() {}
