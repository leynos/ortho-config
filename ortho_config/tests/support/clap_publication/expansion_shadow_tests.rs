//! Pins the prelude-attribute shadowing refusal.

use super::expansion::refuse_unverified_attributes;
use super::imports::CrateScope;
use camino::Utf8Path;
use syn::parse_file;

#[test]
fn an_explicit_test_binding_is_refused() {
    let file =
        parse_file("use evil::test; #[test] fn probe() {}").expect("test source should parse");
    let error =
        refuse_unverified_attributes(&file, &CrateScope::default(), Utf8Path::new("lib.rs"))
            .expect_err("an imported `test` macro must be refused");
    assert!(
        error.to_string().contains("binds `test`"),
        "the refusal should name the shadowed attribute, got {error}",
    );
}

#[test]
fn a_plain_test_attribute_is_accepted() {
    let file = parse_file("#[test] fn probe() {}").expect("test source should parse");
    refuse_unverified_attributes(&file, &CrateScope::default(), Utf8Path::new("lib.rs"))
        .expect("the compiler's own `test` attribute stays accepted");
}
