//! Compile-fail fixture: a repeated `code` member in one entry is rejected.
//!
//! Assigning the numeric member twice in one `exit_code(...)` declaration has
//! no single meaning, so the parser rejects the duplicate leaf.

use ortho_config::OrthoConfig;
use serde::Deserialize;

#[derive(Deserialize, OrthoConfig)]
#[ortho_config(
    output(
        exit_class(name = "success", meaning = "The command completed"),
        exit_code(code = 5, code = 6, class = "success")
    )
)]
struct Bad {
    value: u8,
}

fn main() {}
