//! Tests covering `extends` value parsing and load failure diagnostics.
//!
//! The depth bound and cycle precedence live in
//! [`super::extends_boundary_tests`]; this module owns the `extends` value
//! itself and the failures a malformed or unresolvable reference produces.

use super::super::extends::{get_extends, merge_parent};
use super::super::loader::load_config_file;
use super::super::path::resolve_base_path;
use super::{to_anyhow, with_fresh_root};
use crate::OrthoError;
use anyhow::{Context, Result, anyhow, ensure};
use cap_std::fs::Dir;
use figment::{
    Figment,
    providers::{Format, Toml},
};
use rstest::rstest;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::extends_chain_builder::ENTRY_FILE;

/// One accepted or rejected `extends` value.
enum ExtCase {
    Ok(Option<PathBuf>),
    Err(&'static str),
}

#[rstest]
#[case(
    "extends = \"base.toml\"",
    ExtCase::Ok(Some(PathBuf::from("base.toml")))
)]
#[case("foo = \"bar\"", ExtCase::Ok(None))]
#[case("extends = 1", ExtCase::Err("must be a string"))]
#[case("extends = \"\"", ExtCase::Err("non-empty"))]
#[case("extends = \"dir\"", ExtCase::Ok(Some(PathBuf::from("dir"))))]
fn get_extends_cases(#[case] input: &str, #[case] expected: ExtCase) -> Result<()> {
    let figment = Figment::from(Toml::string(input));
    let actual = get_extends(&figment, Path::new("cfg.toml"));
    match expected {
        ExtCase::Ok(accepted) => {
            let ext = to_anyhow(actual)?;
            ensure!(
                ext == accepted,
                "unexpected extends result {ext:?}; expected {accepted:?}"
            );
        }
        ExtCase::Err(fragment) => {
            let err = expect_extends_error(actual, "get_extends")?;
            // The malformed-value cases must stay a file error: the path in the
            // variant is what tells a user which document to correct.
            let OrthoError::File { path, source } = err.as_ref() else {
                return Err(anyhow!("expected OrthoError::File, received {err:?}"));
            };
            ensure!(path.ends_with("cfg.toml"), "unexpected file path {path:?}");
            ensure!(
                source.to_string().contains(fragment),
                "unexpected error source {source}; expected fragment {fragment}"
            );
        }
    }
    Ok(())
}

/// Assert an `extends` query failed and return the typed error.
fn expect_extends_error(
    result: crate::OrthoResult<Option<PathBuf>>,
    operation: &str,
) -> Result<Arc<OrthoError>> {
    match result {
        Ok(value) => Err(anyhow!("expected {operation} to fail, got {value:?}")),
        Err(err) => Ok(err),
    }
}

/// A failing load: the message reported when the load unexpectedly succeeds,
/// and the fragment the actual error must contain.
struct LoadFailure {
    unexpected_success: &'static str,
    expected_fragment: &'static str,
}

/// Drive one failing `extends` case: stage fixtures, then assert the error.
///
/// `setup` receives the isolation root's [`Dir`] and returns the entry
/// document to load, so each case describes only the filesystem state that
/// provokes its failure. Asserting on an error *fragment* rather than an exact
/// string keeps the case coupled to the diagnosis, not to incidental wording.
fn expect_load_failure<F>(setup: F, failure: &LoadFailure) -> Result<()>
where
    F: FnOnce(&Dir) -> io::Result<String>,
{
    with_fresh_root(|dir, _root, current| {
        let config = setup(dir).map_err(|err| anyhow!(err))?;
        // The setup names the selected file's own contents; writing them as
        // the entry file is what makes the load observe the case's state.
        dir.write(ENTRY_FILE, config.as_bytes())?;
        let Err(err) = load_config_file(current) else {
            return Err(anyhow!(failure.unexpected_success));
        };
        ensure!(
            err.to_string().contains(failure.expected_fragment),
            "unexpected extends error {err}; expected fragment {}",
            failure.expected_fragment
        );
        Ok(())
    })
}

/// Assert both spellings of `extends` resolve to the same parent document.
///
/// A relative base is resolved against the *current file's* directory, while
/// an absolute base is taken as given. Both must land on the fixture written
/// under the isolation root, so the merged `foo` is visible either way; if
/// the relative branch ever resolved against the process working directory,
/// only the absolute case would still pass.
#[rstest]
#[case::relative(false)]
#[case::absolute(true)]
fn load_resolves_relative_and_absolute_extends(#[case] is_abs: bool) -> Result<()> {
    with_fresh_root(|dir, root, current| {
        dir.write("base.toml", b"foo = \"base\"")?;
        let config = if is_abs {
            format!("extends = '{}'", root.join("base.toml").display())
        } else {
            String::from("extends = \"base.toml\"")
        };
        dir.write(ENTRY_FILE, config.as_bytes())?;
        let merged =
            to_anyhow(load_config_file(current))?.context("a present entry file must load")?;
        let value = merged
            .find_value("foo")
            .context("merged figment must contain foo value")?;
        ensure!(
            value.as_str() == Some("base"),
            "unexpected foo value {value:?}"
        );
        Ok(())
    })
}

/// A type change across the chain keeps the base loader's merge order.
///
/// Figment's deep merge is not associative when a value changes type: it
/// replaces on a type change but merges two tables. The loader must therefore
/// merge ancestor-first, as `((grandparent + parent) + child)`, so a child
/// table replaces a scalar parent rather than reviving the grandparent's
/// table. Right-associating the same three documents would leave `inherited`
/// in the result.
#[test]
fn a_type_changing_value_merges_ancestor_first() -> Result<()> {
    with_fresh_root(|dir, _root, current| {
        dir.write("grandparent.toml", b"section = { inherited = 1 }\n")?;
        dir.write(
            "parent.toml",
            b"extends = \"grandparent.toml\"\nsection = 0\n",
        )?;
        dir.write(
            ENTRY_FILE,
            b"extends = \"parent.toml\"\nsection = { local = 2 }\n",
        )?;
        let merged =
            to_anyhow(load_config_file(current))?.context("a three-file chain must load")?;
        let section = merged
            .find_value("section")
            .context("merged figment must contain section")?
            .into_dict()
            .context("the child's section must be a table")?;
        ensure!(
            section.contains_key("local") && !section.contains_key("inherited"),
            "unexpected section {section:?}; a type-changing child must replace the ancestor table"
        );
        Ok(())
    })
}

/// A single-file load returns exactly the metadata its parse produced.
///
/// Starting the parent merge from an empty [`Figment`] would add a `Default`
/// metadata entry for a file with no `extends`, so a caller iterating
/// `Figment::metadata()` would see a provider the load never read.
#[test]
fn a_single_file_load_keeps_its_parsed_metadata() -> Result<()> {
    with_fresh_root(|dir, _root, current| {
        dir.write(ENTRY_FILE, b"level = 0\n")?;
        let loaded =
            to_anyhow(load_config_file(current))?.context("a present entry file must load")?;
        let default_entries: Vec<&str> = loaded
            .metadata()
            .map(|metadata| metadata.name.as_ref())
            .filter(|name| *name == "Default")
            .collect();
        ensure!(
            default_entries.is_empty(),
            "a single-file load must not add default metadata: {default_entries:?}"
        );
        ensure!(
            loaded.metadata().count() == 1,
            "a single-file load should keep one provider, got {}",
            loaded.metadata().count()
        );
        Ok(())
    })
}

/// Assert a parentless current path is rejected before any filesystem work.
///
/// An empty path has no parent, so a relative `extends` cannot be anchored.
/// The resolver must report that as a diagnosis rather than silently resolving
/// against the working directory or panicking.
#[test]
fn resolve_base_path_rejects_path_without_parent() -> Result<()> {
    let err = match resolve_base_path(Path::new(""), PathBuf::from("base.toml")) {
        Ok(path) => return Err(anyhow!("expected resolution to fail, got {path:?}")),
        Err(err) => err,
    };
    ensure!(
        err.to_string()
            .contains("Cannot determine parent directory"),
        "unexpected error {err}"
    );
    Ok(())
}

/// Table of `extends` values that must be rejected, each with its own fixture.
///
/// Both cases exercise a base that is *not* a readable regular file — a
/// directory, and an empty `extends` value. They are separate rows because
/// they fail at different stages: the first reaches the filesystem and is
/// refused for the file kind, the second is rejected on the value before any
/// read is attempted.
#[rstest]
#[case::not_regular_file(
    |root: &Dir| {
        root.create_dir("dir")?;
        Ok("extends = \"dir\"".to_owned())
    },
    LoadFailure {
        unexpected_success: "expected the load to fail when base is not a regular file",
        expected_fragment: "not a regular file",
    }
)]
#[case::empty_extends(
    |root: &Dir| {
        root.write("base.toml", b"")?;
        Ok("extends = \"\"".to_owned())
    },
    LoadFailure {
        unexpected_success: "expected the load to fail when extends value is empty",
        expected_fragment: "non-empty",
    }
)]
fn load_error_cases<F>(#[case] setup: F, #[case] failure: LoadFailure) -> Result<()>
where
    F: FnOnce(&Dir) -> io::Result<String>,
{
    expect_load_failure(setup, &failure)
}

#[test]
fn merge_parent_child_overrides_parent_on_conflicts() -> Result<()> {
    let parent = Figment::from(Toml::string("foo = \"parent\"\nbar = \"parent\""));
    let child = Figment::from(Toml::string("foo = \"child\""));
    let merged = merge_parent(child, parent);
    let foo = merged
        .find_value("foo")
        .context("merged figment must contain foo")?;
    ensure!(
        foo.as_str() == Some("child"),
        "unexpected foo value {foo:?}"
    );
    let bar = merged
        .find_value("bar")
        .context("merged figment must contain bar")?;
    ensure!(
        bar.as_str() == Some("parent"),
        "unexpected bar value {bar:?}"
    );
    Ok(())
}
