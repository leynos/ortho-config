//! Pins the bindings a `use` tree records.

use std::collections::BTreeSet;

use super::imports::{CrateScope, Imports};
use syn::parse_file;

#[test]
fn a_self_group_binds_the_parent_module() {
    let file = parse_file("use evil::anstyle::{self};").expect("test source should parse");
    let imports = Imports::of(&file.items);
    let names: Vec<&String> = imports.explicit_names().collect();
    assert!(
        names.iter().any(|name| name.as_str() == "anstyle"),
        "the module before `{{self}}` is the binding, found {names:?}",
    );
    assert!(
        !names.iter().any(|name| name.as_str() == "self"),
        "`self` is syntax, not a binding name, found {names:?}",
    );
}

#[test]
fn a_deep_self_group_binds_its_immediate_parent() {
    let file = parse_file("use evil::inner::anstyle::{self};").expect("test source should parse");
    let imports = Imports::of(&file.items);
    let names: Vec<&String> = imports.explicit_names().collect();
    assert!(
        names.iter().any(|name| name.as_str() == "anstyle"),
        "the segment immediately before `{{self}}` is the binding, found {names:?}",
    );
    assert!(
        !names.iter().any(|name| name.as_str() == "inner"),
        "an earlier segment is not the binding, found {names:?}",
    );
}

#[test]
fn a_crate_root_alias_glob_refuses_every_name() {
    let file = parse_file("use crate::alias::*;").expect("test source should parse");
    let imports = Imports::of(&file.items);
    let root = parse_file("extern crate evil as alias;").expect("root should parse");
    let mut scope = CrateScope::default();
    scope.set_root_modules(&root);
    assert!(
        imports.may_bind("compile_error", &scope),
        "a glob through a crate-root alias can import an external macro of any name",
    );
}

#[test]
fn a_local_module_glob_binds_only_declared_names() {
    let file = parse_file("use crate::alias::*;").expect("test source should parse");
    let imports = Imports::of(&file.items);
    let scope = CrateScope::default();
    assert!(
        !imports.may_bind("compile_error", &scope),
        "a glob through a local module cannot introduce an undeclared name",
    );
}

#[test]
fn a_declared_module_glob_consults_the_crate_wide_names() {
    let file = parse_file("use crate::inner::*;").expect("test source should parse");
    let imports = Imports::of(&file.items);
    let scope = CrateScope::new(
        BTreeSet::from(["compile_error".to_owned()]),
        BTreeSet::from(["inner".to_owned()]),
        BTreeSet::from(["inner".to_owned()]),
        BTreeSet::new(),
    );
    assert!(
        imports.may_bind("compile_error", &scope),
        "a glob through a declared module can import a name the crate declares",
    );
}
