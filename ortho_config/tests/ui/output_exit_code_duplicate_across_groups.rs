//! Compile-fail fixture: one numeric code mapped in two `output(...)` groups.
//!
//! Forward references across groups are legal, but two mappings for the same
//! number leave the intended class ambiguous and are rejected after collection.

use ortho_config::OrthoConfig;
use serde::Deserialize;

#[derive(Deserialize, OrthoConfig)]
#[ortho_config(
    output(exit_class(name = "success", meaning = "The command completed")),
    output(exit_code(code = 2, class = "success")),
    output(exit_code(code = 2, class = "success"))
)]
struct Bad {
    value: u8,
}

fn main() {}
