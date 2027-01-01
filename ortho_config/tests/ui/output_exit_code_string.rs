//! Compile-fail fixture: a string exit code is rejected.
//!
//! The numeric key is a decimal integer literal, not a quoted spelling; the
//! derive must reject `"5"` so the grammar cannot drift into string parsing.

use ortho_config::OrthoConfig;
use serde::Deserialize;

#[derive(Deserialize, OrthoConfig)]
#[ortho_config(
    output(
        exit_class(name = "success", meaning = "The command completed"),
        exit_code(code = "5", class = "success")
    )
)]
struct Bad {
    value: u8,
}

fn main() {}
