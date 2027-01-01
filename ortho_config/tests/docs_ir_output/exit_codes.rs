//! Exit-code mapping coverage for the documentation IR.
//!
//! The numeric map is stricter than the class list: keys must be canonical
//! decimal spellings from 0 through 255, duplicates are rejected before the
//! decoded map can overwrite one of them, and every entry carries exactly one
//! string `class` member while unrelated future members are ignored. Raw byte
//! decoding is exercised separately from the derive so duplicate and escaped
//! spellings cannot hide behind a generic JSON value.

use anyhow::{Result, anyhow, ensure};
use ortho_config::docs::{DocMetadata, ExitClass, ORTHO_DOCS_IR_VERSION, OutputMetadata};
use ortho_config::{OrthoConfig, OrthoConfigDocs};
use rstest::rstest;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Builds a minimal IR document carrying the supplied output block.
fn doc_with_output(output: &Value) -> Value {
    json!({
        "ir_version": ORTHO_DOCS_IR_VERSION,
        "app_name": "demo-app",
        "bin_name": null,
        "about_id": "demo-app.about",
        "synopsis_id": null,
        "sections": {
            "headings_ids": {
                "name": "ortho.headings.name",
                "synopsis": "ortho.headings.synopsis",
                "description": "ortho.headings.description",
                "options": "ortho.headings.options",
                "environment": "ortho.headings.environment",
                "files": "ortho.headings.files",
                "precedence": "ortho.headings.precedence",
                "exit_status": "ortho.headings.exit_status",
                "examples": "ortho.headings.examples",
                "see_also": "ortho.headings.see_also"
            },
            "discovery": null,
            "precedence": null,
            "examples": [],
            "links": [],
            "notes": []
        },
        "fields": [],
        "subcommands": [],
        "windows": null,
        "output": output
    })
}

/// Decodes an output block from raw JSON text, keeping byte-level errors.
fn decode_raw_output(raw: &str) -> Result<OutputMetadata> {
    let metadata: DocMetadata = serde_json::from_str(raw)?;
    metadata
        .output
        .ok_or_else(|| anyhow!("missing output block"))
}

/// Renders the block as a raw JSON document with a chosen `exit_codes` body.
fn raw_output_with_exit_codes(exit_codes: &str) -> String {
    format!(
        r#"{{"ir_version":"{ORTHO_DOCS_IR_VERSION}","app_name":"a","bin_name":null,"about_id":"a.about","synopsis_id":null,"sections":{{"headings_ids":{{"name":"n","synopsis":"s","description":"d","options":"o","environment":"e","files":"f","precedence":"p","exit_status":"x","examples":"ex","see_also":"se"}},"discovery":null,"precedence":null,"examples":[],"links":[],"notes":[]}},"fields":[],"subcommands":[],"windows":null,"output":{{"exit_codes":{exit_codes}}}}}"#
    )
}

/// A mapping decodes into the ordered map keyed by numeric code.
#[test]
fn exit_codes_decode_in_numeric_order() -> Result<()> {
    let output = decode_raw_output(&raw_output_with_exit_codes(
        r#"{"5":{"class":"external_tool_failure"},"0":{"class":"success"},"2":{"class":"usage"}}"#,
    ))?;

    let entries = output
        .exit_codes
        .iter()
        .map(|(code, record)| (*code, record.class.as_str()))
        .collect::<Vec<_>>();
    ensure!(
        entries == [(0, "success"), (2, "usage"), (5, "external_tool_failure"),],
        "mappings should decode in numeric order, got: {entries:?}"
    );
    Ok(())
}

/// Missing and empty maps decode as empty and serialize omitted.
#[test]
fn absent_and_empty_exit_codes_decode_as_empty() -> Result<()> {
    let absent = decode_raw_output(&raw_output_with_exit_codes("{}"))?;
    ensure!(
        absent.exit_codes.is_empty(),
        "an empty map should decode as empty"
    );
    let encoded = serde_json::to_value(&absent)?;
    ensure!(
        encoded.get("exit_codes").is_none(),
        "an empty map should serialise omitted, got: {encoded}"
    );

    let document = doc_with_output(&json!({}));
    let metadata: DocMetadata = serde_json::from_value(document)?;
    let output = metadata
        .output
        .ok_or_else(|| anyhow!("expected an output block"))?;
    ensure!(
        output.exit_codes.is_empty(),
        "an absent map should decode as empty"
    );
    Ok(())
}

/// A missing, repeated, null, or ill-typed `class` member is rejected.
#[rstest]
#[case::missing(r#"{"0":{}}"#, "missing field `class`")]
#[case::null_member(r#"{"0":{"class":null}}"#, "invalid type: null")]
#[case::numeric_class(r#"{"0":{"class":7}}"#, "invalid type: integer")]
#[case::array_member(r#"{"0":{"class":["success"]}}"#, "invalid type: sequence")]
fn malformed_code_records_are_rejected(#[case] body: &str, #[case] needle: &str) -> Result<()> {
    let error = decode_raw_output(&raw_output_with_exit_codes(body))
        .err()
        .ok_or_else(|| anyhow!("a malformed record must be rejected"))?;
    ensure!(
        error.to_string().contains(needle),
        "expected diagnostic containing {needle:?}, got: {error}"
    );
    Ok(())
}

/// A repeated `class` member inside one entry is a duplicate-field error.
#[test]
fn repeated_class_member_is_rejected() -> Result<()> {
    let error = decode_raw_output(&raw_output_with_exit_codes(
        r#"{"0":{"class":"success","class":"usage"}}"#,
    ))
    .err()
    .ok_or_else(|| anyhow!("a repeated class member must be rejected"))?;
    ensure!(
        error.to_string().contains("duplicate field `class`"),
        "expected a duplicate-field diagnostic, got: {error}"
    );
    Ok(())
}

/// Unrelated future fields inside a record are ignored, not fatal.
#[test]
fn future_code_record_members_are_ignored() -> Result<()> {
    let output = decode_raw_output(&raw_output_with_exit_codes(
        r#"{"0":{"class":"success","since":"1.0","notes":["future"]}}"#,
    ))?;
    ensure!(
        output
            .exit_codes
            .get(&0)
            .is_some_and(|record| record.class == "success"),
        "an unrelated future member must not discard the mapping: {:?}",
        output.exit_codes
    );
    Ok(())
}

/// A non-canonical key spelling is rejected even when it parses as a number.
#[rstest]
#[case::leading_zero("02")]
#[case::plus_sign("+2")]
#[case::space_padded(" 2")]
#[case::negative("-1")]
#[case::above_byte("256")]
#[case::suffixed("2u8")]
fn non_canonical_keys_are_rejected(#[case] key: &str) -> Result<()> {
    let error = decode_raw_output(&raw_output_with_exit_codes(&format!(
        r#"{{"{key}":{{"class":"usage"}}}}"#
    )))
    .err()
    .ok_or_else(|| anyhow!("a non-canonical key must be rejected"))?;
    ensure!(
        error.to_string().contains("invalid exit code key"),
        "expected an invalid-key diagnostic, got: {error}"
    );
    Ok(())
}

/// A repeated key, or an escaped spelling of the same decoded key, is rejected.
#[rstest]
#[case::plain_duplicate(r#"{"2":{"class":"usage"},"2":{"class":"usage"}}"#)]
#[case::escaped_equivalent(r#"{"2":{"class":"usage"},"\u0032":{"class":"usage"}}"#)]
fn duplicate_keys_are_rejected(#[case] body: &str) -> Result<()> {
    let error = decode_raw_output(&raw_output_with_exit_codes(body))
        .err()
        .ok_or_else(|| anyhow!("a duplicate number must be rejected"))?;
    ensure!(
        error.to_string().contains("duplicate exit code `2`"),
        "expected a duplicate-code diagnostic, got: {error}"
    );
    Ok(())
}

/// A map `null` is a type error rather than an empty map.
#[test]
fn null_exit_codes_map_is_rejected() -> Result<()> {
    let mut document = doc_with_output(&json!({}));
    document
        .as_object_mut()
        .ok_or_else(|| anyhow!("document should be an object"))?
        .insert("output".to_owned(), json!({"exit_codes": null}));
    let raw = serde_json::to_string(&document)?;
    let error = decode_raw_output(&raw)
        .err()
        .ok_or_else(|| anyhow!("a null map must be rejected"))?;
    ensure!(
        error.to_string().contains("invalid type: null"),
        "a null map must fail as a type error, got: {error}"
    );
    Ok(())
}

/// Every byte value has a canonical key that round trips through the map.
#[test]
fn every_byte_key_round_trips() -> Result<()> {
    let entries = (0..=255u8)
        .map(|code| (code.to_string(), json!({"class": "success"})))
        .collect::<serde_json::Map<String, Value>>();
    let mut document = doc_with_output(&json!({}));
    document
        .as_object_mut()
        .ok_or_else(|| anyhow!("document should be an object"))?
        .insert("output".to_owned(), json!({"exit_codes": entries}));
    let metadata: DocMetadata = serde_json::from_value(document)?;
    let output = metadata
        .output
        .as_ref()
        .ok_or_else(|| anyhow!("expected an output block"))?;
    ensure!(
        output.exit_codes.len() == 256,
        "all 256 keys should decode, got {} entries",
        output.exit_codes.len()
    );
    let encoded = serde_json::to_value(&metadata)?;
    let block = encoded
        .get("output")
        .ok_or_else(|| anyhow!("output block should serialise"))?;
    let codes = block
        .get("exit_codes")
        .and_then(Value::as_object)
        .ok_or_else(|| anyhow!("exit_codes should serialise as an object"))?;
    ensure!(
        codes.len() == 256 && codes.get("0").is_some() && codes.get("255").is_some(),
        "all 256 canonical keys should serialise, got {} entries",
        codes.len()
    );
    Ok(())
}

/// A derive with out-of-order codes emits a complete ordered map.
#[allow(
    clippy::allow_attributes,
    clippy::duplicated_attributes,
    reason = "Clippy before 1.101 keys repeated non-string derive-helper members by name, while newer Clippy only checks lint-level attributes; an expectation would be unfulfilled on newer toolchains"
)]
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(
    prefix = "MAP",
    output(
        exit_class(name = "success", meaning = "The command completed"),
        exit_class(name = "usage", meaning = "The invocation was invalid"),
        exit_code(code = 5, class = "usage"),
        exit_code(code = 0, class = "success"),
        exit_code(code = 2, class = "usage")
    )
)]
struct OrderedOutputConfig {
    value: u8,
}

/// The derived metadata carries the complete mapping in numeric order.
#[test]
fn derive_emits_complete_exit_code_map() -> Result<()> {
    let metadata = OrderedOutputConfig::get_doc_metadata();
    let output = metadata
        .output
        .ok_or_else(|| anyhow!("expected an output block from the derive"))?;
    let entries = output
        .exit_codes
        .iter()
        .map(|(code, record)| (*code, record.class.as_str()))
        .collect::<Vec<_>>();
    ensure!(
        entries == [(0, "success"), (2, "usage"), (5, "usage")],
        "the derived map should keep numeric order, got: {entries:?}"
    );
    Ok(())
}

mod renamed_crate {
    //! The derive refers to the facade through a renamed crate alias.
    //!
    //! A nested module proves the emitted tokens use the configured crate path.
    //! All crate references live behind `ortho_config as aliased_cfg`, so an
    //! absolute `ortho_config::` path in the generated code would fail to
    //! compile here rather than pass unnoticed.

    use aliased_cfg::{OrthoConfig, OrthoConfigDocs};
    use ortho_config as aliased_cfg;
    use serde::Deserialize;

    /// Config declared through the renamed alias with a complete mapping.
    #[derive(Deserialize, OrthoConfig)]
    #[ortho_config(
        crate = "aliased_cfg",
        prefix = "ALIAS",
        output(
            exit_class(name = "success", meaning = "The command completed"),
            exit_code(code = 0, class = "success")
        )
    )]
    pub struct AliasedConfig {
        /// Value field required by the derive.
        pub value: u8,
    }

    /// The generated metadata uses the aliased crate path and keeps the map.
    #[test]
    pub fn renamed_crate_path_emits_exit_codes() {
        // Constructing the derived config proves the struct stays usable
        // beside its generated metadata, rather than being dead test code.
        let config = AliasedConfig { value: 7 };
        assert_eq!(
            config.value, 7,
            "the derived config should retain its field"
        );
        let metadata = AliasedConfig::get_doc_metadata();
        let output = metadata.output.expect("output block should be emitted");
        assert_eq!(
            output
                .exit_codes
                .get(&0)
                .map(|record| record.class.as_str()),
            Some("success"),
            "the renamed crate path should still emit the numeric mapping"
        );
    }
}

/// Classes and codes round trip together with author order and text intact.
#[test]
fn classes_and_codes_round_trip() -> Result<()> {
    let declared = json!({
        "exit_classes": [
            {"name": "usage", "meaning": "The invocation was invalid"},
            {"name": "success", "meaning": "The command completed — nothing to do"}
        ],
        "exit_codes": {
            "0": {"class": "success"},
            "2": {"class": "usage"},
            "5": {"class": "usage"}
        }
    });
    let metadata: DocMetadata = serde_json::from_value(doc_with_output(&declared))?;
    let encoded = serde_json::to_value(&metadata)?;
    ensure!(
        encoded.get("output") == Some(&declared),
        "classes and codes should round trip, got: {:?}",
        encoded.get("output")
    );
    let output = metadata
        .output
        .ok_or_else(|| anyhow!("expected an output block"))?;
    ensure!(
        output.exit_classes
            == [
                ExitClass {
                    name: "usage".to_owned(),
                    meaning: "The invocation was invalid".to_owned(),
                },
                ExitClass {
                    name: "success".to_owned(),
                    meaning: "The command completed — nothing to do".to_owned(),
                },
            ],
        "class order and text should stay verbatim"
    );
    Ok(())
}
