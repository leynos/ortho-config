//! Qualified lookalikes retain their own defaults and scalar merge semantics.

extern crate alloc;

use serde::{Deserialize, Serialize};

mod custom {
    //! Neither wrapper implements the standard container API.

    #[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
    pub struct Option<T>(pub T);

    #[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
    pub struct Vec<T>(pub T);
}

#[derive(Debug, Deserialize, Serialize, ortho_config::OrthoConfig)]
struct Settings {
    #[ortho_config(skip_cli, default = custom::Option(1))]
    maybe: custom::Option<u32>,
    #[ortho_config(skip_cli, default = custom::Vec(2))]
    items: custom::Vec<u32>,
    #[ortho_config(skip_cli)]
    bare: Option<u32>,
    #[ortho_config(skip_cli)]
    qualified: ::core::option::Option<u32>,
    #[ortho_config(skip_cli, default = Vec::new())]
    sequence: ::alloc::vec::Vec<u32>,
    #[ortho_config(skip_cli, default = Vec::new())]
    standard: std::vec::Vec<u32>,
}

fn main() {}
