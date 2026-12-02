//! Derive-expansion coverage for the flatten diagnostic.

use crate::expand_ortho_config;
use anyhow::{Result, anyhow, ensure};
use syn::{DeriveInput, parse_quote};

/// The flatten diagnostic is emitted through the derive expansion path.
///
/// This starts from a flattened, skipped field whose clap default is inferred
/// because `cli_default_as_absent` is set, so the test reaches the diagnostic
/// the derive actually emits rather than calling the classifier directly.
#[test]
fn flattened_inferred_default_is_rejected_through_expansion() -> Result<()> {
    let input: DeriveInput = parse_quote! {
        struct Demo {
            #[serde(flatten)]
            #[ortho_config(skip_cli, cli_default_as_absent)]
            #[arg(default_value_t = 3)]
            extra: Extra,
        }
    };
    let Err(err) = expand_ortho_config(&input) else {
        return Err(anyhow!("expected the flatten diagnostic"));
    };
    let message = err.to_string();
    ensure!(
        message.contains("unsupported on field `extra`") && message.contains("inferred default"),
        "unexpected diagnostic: {message}"
    );
    Ok(())
}
