//! Telemetry emitted for explicit selectors and required candidates.
//!
//! These cases share `discovery_telemetry.rs`'s capture harness. They live in
//! a submodule because that suite would otherwise exceed the repository's
//! 400-line file cap, and the neighbouring `load_source` and `policy_telemetry`
//! modules already establish the pattern.

use super::capture_support::{capture, only, write_fixture, write_fixture_with};
use super::discovery_builder::discovery_with;
use ortho_config::{AutomaticMode, ConfigDiscovery, DiscoveryScope, MapEnv};
use rstest::rstest;
use std::sync::Arc;

/// Build discovery around one missing required path and a closed XDG base.
///
/// The caller owns `empty`: it must stay alive for the test, and its only XDG
/// base keeps a host `/etc/xdg/demo/config.toml` out of the candidate list.
fn missing_required_discovery(empty: &tempfile::TempDir) -> ConfigDiscovery {
    ConfigDiscovery::builder("demo")
        .clear_project_roots()
        .add_required_path("/nonexistent/required.toml")
        .env_source(Arc::new(
            MapEnv::new().with_var("XDG_CONFIG_DIRS", empty.path()),
        ))
        .build()
}

/// A source that holds one selector and cannot report a working directory.
#[derive(Debug)]
struct NoWorkingDirectory(MapEnv);

impl ortho_config::EnvSource for NoWorkingDirectory {
    fn get(&self, key: &str) -> Option<std::ffi::OsString> {
        self.0.get(key)
    }

    fn current_dir(&self) -> std::io::Result<std::path::PathBuf> {
        Err(std::io::Error::other("deleted"))
    }
}

/// A missing required candidate is reported as a required failure.
///
/// The terminal outcome is still `not_found`; the per-candidate event is what
/// distinguishes "nothing was there" from "the path you insisted on was not".
#[test]
fn a_missing_required_candidate_reports_a_required_failure() {
    let empty = tempfile::tempdir().expect("a temporary directory should be creatable");
    let discovery = missing_required_discovery(&empty);

    let events = capture(|| discovery.load_first_partitioned());

    // The doc comment above promises the terminal outcome stays `not_found`;
    // pin it, since that distinction is the whole point of the test.
    assert_eq!(
        only(&events, "discovery.load").field("outcome"),
        "not_found",
        "a missing required candidate should leave the terminal outcome not_found"
    );

    let candidate = only(&events, "discovery.candidate");
    assert_eq!(
        candidate.field("outcome"),
        "required_failure",
        "the candidate event should report a required failure"
    );
    assert_eq!(
        candidate.field("required"),
        "true",
        "the candidate event should mark the failure required"
    );
}

/// A candidate failure names the rung that produced the candidate and why it
/// failed, both drawn from closed vocabularies.
#[test]
fn a_candidate_failure_carries_source_and_category() {
    let empty = tempfile::tempdir().expect("a temporary directory should be creatable");
    let discovery = missing_required_discovery(&empty);

    let events = capture(|| discovery.load_first_partitioned());

    let candidate = only(&events, "discovery.candidate");
    assert_eq!(
        candidate.field("source"),
        "required_explicit",
        "the candidate source should name the required explicit rung"
    );
    assert_eq!(
        candidate.field("category"),
        "file",
        "the candidate category should be file"
    );
}

/// A selector-supplied candidate that fails to parse is a required failure.
#[test]
fn a_selector_candidate_failure_is_labelled_selector() {
    let dir = tempfile::tempdir().expect("a temporary directory should be creatable");
    let path = write_fixture_with(dir.path(), "broken.toml", "this is not toml = = =\n")
        .expect("fixture should be written");

    // XDG_CONFIG_DIRS pins the base-directory search to the fixture
    // directory, isolating the test from any real /etc/xdg configuration on
    // the host while leaving the selector parse-failure path untouched.
    let discovery = discovery_with(
        MapEnv::new()
            .with_var("DEMO_CONFIG", &path)
            .with_var("XDG_CONFIG_DIRS", dir.path()),
    );
    let events = capture(|| discovery.load_first());

    let candidate = only(&events, "discovery.candidate");
    assert_eq!(
        candidate.field("source"),
        "selector",
        "the candidate source should be selector"
    );
    assert_eq!(
        candidate.field("category"),
        "file",
        "the candidate category should be file"
    );
    assert_eq!(
        candidate.field("required"),
        "true",
        "the selector candidate should be required"
    );
    assert_eq!(
        candidate.field("outcome"),
        "required_failure",
        "the selector candidate should report a required failure"
    );
}

/// A failed selector stays a required failure when a later fallback loads.
///
/// The terminal event reports the winning fallback, so the candidate event is
/// the only place the selector's failure is visible. Its `required` field is
/// what tells an operator the load ultimately failed despite that success.
#[test]
fn a_failed_selector_reports_required_failure_before_a_fallback() {
    let dir = tempfile::tempdir().expect("a temporary directory should be creatable");
    let fallback = write_fixture(dir.path(), "fallback.toml").expect("fixture should be written");
    let missing = dir.path().join("missing.toml");

    let discovery = ConfigDiscovery::builder("demo")
        .env_var("DEMO_CONFIG")
        .add_explicit_path(&fallback)
        .clear_project_roots()
        .env_source(Arc::new(MapEnv::new().with_var("DEMO_CONFIG", &missing)))
        .build();
    let events = capture(|| discovery.load_first());

    let candidate = only(&events, "discovery.candidate");
    assert_eq!(
        candidate.field("source"),
        "selector",
        "the failed candidate source should be selector"
    );
    assert_eq!(
        candidate.field("required"),
        "true",
        "the failed selector candidate should be required"
    );
    assert_eq!(
        candidate.field("outcome"),
        "required_failure",
        "the failed selector candidate should report a required failure"
    );

    let load = only(&events, "discovery.load");
    assert_eq!(
        load.field("outcome"),
        "success",
        "the terminal event should report the fallback success"
    );
    assert_eq!(
        load.field("source"),
        "explicit",
        "the terminal event should name the explicit fallback"
    );
}

/// Which assembly failure a telemetry case exercises.
#[derive(Clone, Copy)]
enum AssemblySubject {
    /// `add_required_path("")` names no file.
    EmptyRequiredPath,
    /// A relative selector whose source cannot report a directory.
    UnanchorableSelector,
}

impl AssemblySubject {
    /// The bounded source label the failure must carry.
    const fn expected_source(self) -> &'static str {
        match self {
            Self::EmptyRequiredPath => "required_explicit",
            Self::UnanchorableSelector => "selector",
        }
    }
}

/// Capture the candidate event for one assembly failure in one traversal.
fn assembly_failure_events(
    subject: AssemblySubject,
    is_scoped: bool,
) -> std::io::Result<Vec<super::capture_support::Captured>> {
    let empty = tempfile::tempdir()?;
    let discovery = match subject {
        AssemblySubject::EmptyRequiredPath => ConfigDiscovery::builder("demo")
            .clear_project_roots()
            .add_required_path("")
            .env_source(Arc::new(
                MapEnv::new().with_var("XDG_CONFIG_DIRS", empty.path()),
            ))
            .build(),
        AssemblySubject::UnanchorableSelector => {
            // Pin the XDG base too: an unset `XDG_CONFIG_DIRS` makes discovery
            // search `/etc/xdg`, whose contents could add a candidate-failure
            // event and break the single-event assertion for a reason that has
            // nothing to do with the selector.
            let source = NoWorkingDirectory(
                MapEnv::new()
                    .with_var("DEMO_CONFIG", "chosen.toml")
                    .with_var("XDG_CONFIG_DIRS", empty.path()),
            );
            ConfigDiscovery::builder("demo")
                .clear_project_roots()
                .env_var("DEMO_CONFIG")
                .env_source(Arc::new(source))
                .build()
        }
    };
    Ok(capture(|| {
        if is_scoped {
            drop(
                discovery
                    .compose_scoped_layers(AutomaticMode::StackScopes, &[DiscoveryScope::User]),
            );
        } else {
            drop(discovery.load_first_partitioned());
        }
    }))
}

/// An assembly failure is reported with its own source and required outcome.
///
/// Both failures happen before any candidate exists, so the candidate event is
/// the only evidence that the input was refused. Labelling an empty required
/// path `selector` would send an operator to inspect an environment variable
/// that may not even be configured. Both traversals have their own
/// assembly-error loop, so each is exercised; the scoped one also reports its
/// own operation.
#[rstest]
#[case::empty_flat(AssemblySubject::EmptyRequiredPath, false)]
#[case::empty_scoped(AssemblySubject::EmptyRequiredPath, true)]
#[case::unanchorable_flat(AssemblySubject::UnanchorableSelector, false)]
#[case::unanchorable_scoped(AssemblySubject::UnanchorableSelector, true)]
fn an_assembly_failure_reports_its_source(
    #[case] subject: AssemblySubject,
    #[case] is_scoped: bool,
) {
    let expected = subject.expected_source();
    // `expect` is allowed inside a `#[test]` function; the helper returns the
    // error so no panic path lives outside one.
    let events = assembly_failure_events(subject, is_scoped)
        .expect("assembly failure events should be capturable");
    let candidate = only(&events, "discovery.candidate");
    assert_eq!(
        candidate.field("source"),
        expected,
        "the failure should be labelled with its own source"
    );
    assert_eq!(
        candidate.field("outcome"),
        "required_failure",
        "the failure should be a required failure"
    );
    assert_eq!(
        candidate.field("category"),
        "file",
        "the failure should still be a file failure"
    );
    if is_scoped {
        assert_eq!(
            candidate.field("operation"),
            "compose_layers",
            "the scoped walk should report its own operation"
        );
    }
}
