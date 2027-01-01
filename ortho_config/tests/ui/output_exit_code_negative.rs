//! Compile-fail fixture: a negative exit code literal is rejected.
//!
//! Process status codes are byte-valued on the documented surface, so a
//! signed literal must fail at the derive rather than be truncated or wrapped.

use ortho_config::OrthoConfig;
use serde::Deserialize;

#[derive(Deserialize, OrthoConfig)]
#[ortho_config(
    output(
        exit_class(name = "success", meaning = "The command completed"),
        exit_code(code = -1, class = "success")
    )
)]
struct Bad {
    value: u8,
}

fn main() {}
