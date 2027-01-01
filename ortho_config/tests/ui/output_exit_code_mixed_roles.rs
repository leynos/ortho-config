//! Compile-fail fixture: one class mapped to both zero and a positive code.
//!
//! Code zero means success and positive codes mean failure, so sharing a class
//! across the two roles would let a consumer mistake a failure for success.

use ortho_config::OrthoConfig;
use serde::Deserialize;

#[derive(Deserialize, OrthoConfig)]
#[ortho_config(
    output(
        exit_class(name = "done", meaning = "The command finished"),
        exit_code(code = 0, class = "done"),
        exit_code(code = 1, class = "done")
    )
)]
struct Bad {
    value: u8,
}

fn main() {}
