//! Parity coverage for a `CsvEnv` provider with a registered value parser.
//!
//! The parent suite owns the child-process probe machinery; this module adds a
//! case whose provider accepts `FLAG=1` through a strict Boolean parser while
//! leaving an integer sibling on the default numeric rule.

use super::*;

/// Accept only the exact Boolean spellings `true`, `false`, `1`, and `0`.
fn strict_bool(raw: &str) -> Result<Value, figment::error::Error> {
    match raw {
        "true" | "1" => Ok(true.into()),
        "false" | "0" => Ok(false.into()),
        other => Err(figment::error::Error::from(format!(
            "`{other}` is not an accepted Boolean spelling"
        ))),
    }
}

/// Provider registering the strict parser, used by both parity paths.
fn value_parser_provider() -> CsvEnv {
    CsvEnv::prefixed(PROCESS_PROBE_PREFIX)
        .split("__")
        .value_parser("flag", strict_bool)
}

#[test]
#[ignore = "run by parity tests with an isolated child environment"]
fn value_parser_process_probe() {
    emit_process_data(&value_parser_provider()).expect("emit value-parser process provider data");
}

/// A registered parser and the default integer rule agree across both paths.
#[test]
fn registered_value_parsers_match_the_process_backed_provider() {
    let pairs = [
        (format!("{PROCESS_PROBE_PREFIX}FLAG"), String::from("1")),
        (format!("{PROCESS_PROBE_PREFIX}JOBS"), String::from("1")),
    ];

    assert_provider_parity_with(
        value_parser_provider(),
        "value_parser_parity::value_parser_process_probe",
        &pairs,
        |injected| {
            let dict = default_dict(injected)?;
            ensure!(
                matches!(dict.get("flag"), Some(Value::Bool(_, true))),
                "the registered parser must convert `1` to true, got {:?}",
                dict.get("flag")
            );
            ensure!(
                dict.get("jobs").and_then(Value::to_u128) == Some(1),
                "the unregistered sibling must stay numeric, got {:?}",
                dict.get("jobs")
            );
            Ok(())
        },
    )
    .expect("registered value parsers should match the process-backed provider");
}
