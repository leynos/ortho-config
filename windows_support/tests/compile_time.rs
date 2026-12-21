//! Downstream code must obtain teardown confirmation from the supervisor.
#[test]
fn cannot_forge_confirmation() {
    trybuild::TestCases::new().compile_fail("tests/ui/forge_confirmation.rs");
}
