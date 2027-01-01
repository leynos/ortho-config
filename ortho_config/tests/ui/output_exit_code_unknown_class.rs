//! Compile-fail fixture: a mapping targeting an undeclared class is rejected.
//!
//! A numeric code may only report a class declared by some `exit_class(...)`
//! entry in the same command, so a dangling target fails the derive.

use ortho_config::OrthoConfig;
use serde::Deserialize;

#[derive(Deserialize, OrthoConfig)]
#[ortho_config(
    output(
        exit_class(name = "success", meaning = "The command completed"),
        exit_code(code = 5, class = "external_tool_failure")
    )
)]
struct Bad {
    value: u8,
}

fn main() {}
