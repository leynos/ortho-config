//! Compile-pass test for the public policy API.

use cargo_orthohelp::policy::{
    ExceptionKind, ExceptionScope, PolicyConfig, PolicyException, PolicyInputs, PolicyMode,
    PolicyResult, PolicySeverity, SourceLocation, evaluate,
};

fn main() {
    let config = PolicyConfig {
        exceptions: vec![PolicyException {
            kind: ExceptionKind::Verb,
            name: "list".to_owned(),
            reason: "compatibility".to_owned(),
            command_path: None,
        }],
        ..PolicyConfig::default()
    };
    let report = evaluate(&config, &PolicyInputs::default());
    assert_eq!(report.exceptions, config.exceptions);

    // `PolicyResult` is `#[non_exhaustive]`, so it is built through its
    // constructors rather than a struct literal; an additive field must not
    // stop this test from compiling.
    let finding = PolicyResult::new(
        "agent-native.example",
        "example",
        PolicySeverity::Warn,
        "example message",
    )
    .with_replacement("--json")
    .with_location(SourceLocation {
        file: "Cargo.toml".to_owned(),
        range: None,
    });
    assert_eq!(finding.replacement.as_deref(), Some("--json"));

    let exception = report
        .exceptions
        .first()
        .expect("one configured exception is published");
    let scope = ExceptionScope::from(exception);
    assert!(scope.covers(
        ExceptionKind::Verb,
        "list",
        &["demo".to_owned(), "list".to_owned()]
    ));
    assert_eq!(report.mode, PolicyMode::Off);
}
// weave: run 'weave explain cargo-orthohelp/tests/ui/policy_public_api.rs' for per-hunk detail, 'weave check' to verify your resolution
