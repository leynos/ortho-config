//! Compile-fail fixture: an exit code above 255 is rejected.
//!
//! The numeric range is fixed at one byte; a value such as 256 cannot be
//! represented on the wire and must not be silently reduced.

use ortho_config::OrthoConfig;
use serde::Deserialize;

#[derive(Deserialize, OrthoConfig)]
#[ortho_config(
    output(
        exit_class(name = "success", meaning = "The command completed"),
        exit_code(code = 256, class = "success")
    )
)]
struct Bad {
    value: u8,
}

fn main() {}
