//! Compile-fail fixture: the spelling opt-out does not accept `true`.
//!
//! `cli_short = false` disables the short flag; the way to derive it is to omit
//! the key. Accepting `true` would give one spelling two meanings, so the derive
//! rejects it and names both accepted forms.

use ortho_config::OrthoConfig;

#[derive(OrthoConfig)]
struct Bad {
    #[ortho_config(cli_short = true)]
    endpoint: String,
}

fn main() {}
