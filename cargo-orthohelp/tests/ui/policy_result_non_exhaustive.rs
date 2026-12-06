//! Compile-fail test for `PolicyResult` construction outside the crate.

use cargo_orthohelp::policy::{PolicyResult, PolicySeverity};

fn main() {
    let _finding = PolicyResult {
        rule_id: "rule".to_owned(),
        code: "code".to_owned(),
        severity: PolicySeverity::Warn,
        message: "message".to_owned(),
        location: None,
        replacement: None,
    };
}
