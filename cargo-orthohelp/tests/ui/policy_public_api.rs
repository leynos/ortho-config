//! Compile-pass test for the public policy API.

use cargo_orthohelp::policy::config::PolicyConfigMetadata;
use cargo_orthohelp::policy::{
    ExceptionKind, ExceptionScope, PolicyConfig, PolicyException, PolicyInputs, PolicyMode,
    PolicyResult, PolicySeverity, RuleLevelError, RuleLevels, SourceLocation, evaluate,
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
    let levels = RuleLevels::try_new([(
        "agent-native.config.redundant-exception",
        PolicySeverity::Deny,
    )])
    .expect("inventory rule id is accepted");
    assert_eq!(
        levels.level_for("agent-native.config.redundant-exception"),
        Some(PolicySeverity::Deny)
    );
    let invalid: Result<RuleLevels, RuleLevelError> = RuleLevels::try_new([(
        "agent-native.config.unknown",
        PolicySeverity::Warn,
    )]);
    assert!(invalid.is_err());
    let inputs = PolicyInputs::with_rule_levels(levels);
    assert_eq!(
        inputs
            .rule_levels()
            .level_for("agent-native.config.redundant-exception"),
        Some(PolicySeverity::Deny)
    );
    let report = evaluate(&config, &inputs);
    assert_eq!(report.exceptions, config.exceptions);

    let metadata = PolicyConfigMetadata::default();
    let advertised = metadata.advertisement();
    assert_eq!(advertised.mode, PolicyMode::Off);
    let (resolved, resolved_inputs) = metadata.resolve();
    assert_eq!(resolved.mode, PolicyMode::Off);
    assert!(resolved_inputs.rule_levels().is_empty());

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
