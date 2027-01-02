//! Compile-time checks for public API contracts and macro diagnostics.

/// Check that public APIs compile from downstream-style crates.
#[test]
fn public_api_contracts_compile_for_downstream_crates() {
    let t = trybuild::TestCases::new();
    #[cfg(feature = "yaml")]
    t.pass("tests/trybuild/yaml_options.rs");
    t.pass("tests/trybuild/public_api_contracts.rs");
    t.pass("tests/trybuild/renderer_declaration.rs");
    t.pass("tests/trybuild/required_schema_expression_id.rs");
    t.pass("tests/trybuild/skip_cli_ordinary.rs");
    t.pass("tests/trybuild/source_aware_composition.rs");
    t.pass("tests/trybuild/step_return_aliases.rs");
}

#[test]
fn macro_errors_match_expected_diagnostics() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/*.rs");
}
