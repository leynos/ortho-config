//! Using generated helpers must not leave unfulfilled lint expectations.

#![deny(warnings, dead_code, unfulfilled_lint_expectations)]

use ortho_config::{MapEnv, OrthoConfig};
use serde::Deserialize;
use std::sync::Arc;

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
    let env = Arc::new(MapEnv::new());
    let args = ["example", "--port", "80"];
    let _ = Plain::compose_layers_from_iter_with_env(args, env.clone());
    let _ = Profiled::compose_layers_from_iter_with_env(args, env.clone());
    let plain = Plain::load_from_iter_with_env(args, env.clone()).expect("load plain");
    let profiled = Profiled::load_from_iter_with_env(args, env).expect("load profiled");
    assert_eq!(plain.port, profiled.port, "both routes should retain the port");
}
