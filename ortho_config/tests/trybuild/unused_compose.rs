//! Private consumers can read settings without invoking any generated loader.

#![deny(warnings, dead_code, unfulfilled_lint_expectations)]

use ortho_config::OrthoConfig;
use serde::Deserialize;

#[derive(Deserialize, OrthoConfig)]
struct Plain {
    port: u16,
}

#[derive(Deserialize, OrthoConfig)]
#[ortho_config(profiles)]
struct Profiled {
    port: u16,
}

fn main() {
    let plain = Plain { port: 80 };
    let profiled = Profiled { port: plain.port };
    assert_eq!(profiled.port, 80, "the port should be preserved");
}
