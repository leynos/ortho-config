//! Compile-fail fixture: an unknown nested `cli(...)` key is rejected.
//!
//! The four accepted keys are `long`, `short`, `value_name`, and
//! `hide_in_help`. A near miss such as `no_short` used to be accepted and
//! discarded, so an author who guessed at an opt-out spelling believed it had
//! taken effect while the derived short flag was still emitted.

use ortho_config::OrthoConfig;

#[derive(OrthoConfig)]
struct Bad {
    #[ortho_config(cli(no_short))]
    endpoint: String,
}

fn main() {}
