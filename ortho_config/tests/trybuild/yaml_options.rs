//! Public re-export supports the non-exhaustive options builder on stable Rust.

use ortho_config::serde_saphyr;

fn main() {
    let _options: serde_saphyr::Options = serde_saphyr::options! {
        strict_booleans: true,
        budget: serde_saphyr::budget! { max_depth: 32 },
    };
}
