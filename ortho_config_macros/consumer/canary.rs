//! Built by the fresh-consumer check from the packaged crate; never run.

#[derive(Debug, serde::Deserialize, serde::Serialize, ortho_config_macros::OrthoConfig)]
struct Config {
    name: Option<String>,
}

fn main() {
    let load = <Config as ortho_config::OrthoConfig>::load;
    let _ = load;
}
