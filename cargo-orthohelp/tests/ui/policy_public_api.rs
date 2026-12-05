//! Compile-pass test for the public policy API.

use cargo_orthohelp::policy::{
    ExceptionKind, ExceptionScope, PolicyConfig, PolicyException, PolicyInputs, PolicyMode,
    PolicyResult, PolicySeverity, evaluate,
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

    // A finding is built through its constructors: the struct is
    // `#[non_exhaustive]`, so a literal no longer compiles outside the crate.
    let finding = PolicyResult::new("agent-native.example", "example", PolicySeverity::Warn, "text")
        .with_replacement("--json");
    assert_eq!(finding.replacement.as_deref(), Some("--json"));

    // The one exception matcher is public so every rule group and validator
    // resolves an exception the same way.
    let scope = ExceptionScope::from(&config.exceptions[0]);
    let path = vec!["tool".to_owned(), "list".to_owned()];
    assert!(scope.covers(ExceptionKind::Verb, "list", &path));
    assert_eq!(report.mode, PolicyMode::Off);
}