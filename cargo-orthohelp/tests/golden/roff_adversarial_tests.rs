//! Adversarial renderer tests for roff man page generation.
//!
//! Issue #435 reported that a metadata value carrying a line break could start
//! a roff request of its own, and that command names were written without any
//! macro-safe escaping. These tests render complete pages from hostile
//! metadata, so a regression in any single sink is caught at the layer a
//! reader would see rather than only inside the encoder.
//!
//! The payload names a marker that only a *request* could execute: `.tm`
//! writes to the processor's standard error and `.so` tries to include a file.
//! A page that merely renders the payload as text executes neither, so each
//! case compares its request-name sequence with that of a benign twin rendered
//! from the same metadata shape. An injected request adds a name even when it
//! is one the renderer legitimately uses elsewhere, such as `.SH`.

use cargo_orthohelp::ir::{
    LocalizedConfigDiscoveryMeta, LocalizedDeprecation, LocalizedDocMetadata, LocalizedExample,
    LocalizedFieldMetadata, LocalizedHeadings, LocalizedLink, LocalizedPathPattern,
    LocalizedPrecedenceMeta,
};
use cargo_orthohelp::roff::escape::RawText;
use cargo_orthohelp::roff::{RoffConfig, generate_to_string};
use cargo_orthohelp::schema::{
    CliMetadata, ConfigFormat, DefaultValue, EnvMetadata, FileMetadata, SourceKind, ValueType,
};
use insta::assert_snapshot;
use rstest::rstest;

use super::roff_oracle::assert_same_request_sequence;
use super::roff_tests::{default_headings, make_test_metadata};

/// Marker that distinguishes an executed request from rendered text.
const INJECTION_MARKER: &str = "ROFF-INJECTION-MARKER";

/// A harmless value used to render the benign twin of an adversarial page.
///
/// The twin has the same metadata shape, so it emits the same requests; only
/// its text differs. Comparing the two sequences catches an injected request
/// of any name rather than only names outside the renderer's vocabulary.
const BENIGN_VALUE: &str = "value";

/// A value that tries to start requests with LF, CR, and CRLF separators.
fn injection_payload() -> String {
    format!("value\r\u{0}.tm {INJECTION_MARKER}\n\u{0}.so /nonexistent-{INJECTION_MARKER}")
}

/// Renders a page from default metadata after the case applies its values.
fn render_with(mutate: impl FnOnce(&mut LocalizedDocMetadata, &mut RoffConfig)) -> String {
    let mut metadata = make_test_metadata(default_headings(), "test-app", "A test application.");
    let mut config = RoffConfig::default();
    mutate(&mut metadata, &mut config);
    generate_to_string(&metadata, &config)
}

/// Renders a page with one separate man page per subcommand.
fn render_split(mutate: impl FnOnce(&mut LocalizedDocMetadata, &mut RoffConfig)) -> String {
    render_with(|metadata, config| {
        config.should_split_subcommands = true;
        mutate(metadata, config);
    })
}

/// A backslash in a command name must reach the page as a literal backslash.
///
/// A macro argument is interpreted once more than body text, so a doubled
/// backslash would be re-read as the start of an escape: `.B tool\\fBtail`
/// switches the font mid-name. The `\(rs` glyph survives that extra layer.
#[test]
fn backslash_in_command_name_survives_as_a_glyph() {
    let rendered = render_with(|metadata, _| {
        metadata.bin_name = Some(r"tool\fBtail".to_owned());
    });

    assert!(
        rendered.contains(".B tool\\(rsfBtail\n"),
        "the synopsis should carry the glyph-encoded name: {rendered}"
    );
    assert!(
        !rendered.contains(r"tool\\fBtail"),
        "a doubled backslash would be re-read as an escape: {rendered}"
    );
}

/// One untrusted metadata sink exercised by the adversarial cases.
///
/// A sink is wherever a metadata value is stored before the renderer encodes
/// it, so the table below covers each syntactic slot the encoders serve.
#[derive(Clone, Copy, Debug)]
enum Sink {
    AppName,
    BinName,
    About,
    Synopsis,
    Headings,
    LinkUri,
    Subcommand,
    TitleDate,
    TitleSource,
    TitleManual,
}

impl Sink {
    /// Writes `payload` into this sink.
    fn apply<'a>(
        self,
        metadata: &mut LocalizedDocMetadata,
        config: &mut RoffConfig,
        text: impl Into<RawText<'a>>,
    ) {
        let payload = text.into().as_str();
        match self {
            Self::AppName => payload.clone_into(&mut metadata.app_name),
            Self::BinName => metadata.bin_name = Some(payload.to_owned()),
            Self::About => payload.clone_into(&mut metadata.about),
            Self::Synopsis => metadata.synopsis = Some(payload.to_owned()),
            Self::Headings => {
                payload.clone_into(&mut metadata.sections.headings.name);
                payload.clone_into(&mut metadata.sections.headings.commands);
                // The COMMANDS heading is only emitted when a subcommand
                // exists, so a benign one makes the heading reachable.
                metadata.subcommands = vec![subcommand(metadata, BENIGN_VALUE)];
            }
            Self::LinkUri => {
                metadata.sections.links = vec![LocalizedLink {
                    text: Some("link text".to_owned()),
                    uri: format!("https://example.invalid/{payload}"),
                }];
            }
            Self::Subcommand => {
                // Both the inline `.SS` name and its about text.
                metadata.subcommands = vec![subcommand(metadata, payload)];
            }
            Self::TitleDate => config.date = Some(payload.to_owned()),
            Self::TitleSource => config.source = Some(payload.to_owned()),
            Self::TitleManual => config.manual = Some(payload.to_owned()),
        }
    }
}

/// Builds one subcommand whose name and about text both carry `value`.
fn subcommand<'a>(
    parent: &LocalizedDocMetadata,
    text: impl Into<RawText<'a>>,
) -> LocalizedDocMetadata {
    let value = text.into().as_str();
    let mut sub = make_test_metadata(parent.sections.headings.clone(), value, value);
    sub.bin_name = Some(value.to_owned());
    sub
}

#[rstest]
#[case(Sink::AppName)]
#[case(Sink::BinName)]
#[case(Sink::About)]
#[case(Sink::Synopsis)]
#[case(Sink::Headings)]
#[case(Sink::LinkUri)]
#[case(Sink::Subcommand)]
#[case(Sink::TitleDate)]
#[case(Sink::TitleSource)]
#[case(Sink::TitleManual)]
fn each_sink_encodes_the_payload(#[case] sink: Sink) {
    let rendered =
        render_with(|metadata, config| sink.apply(metadata, config, &injection_payload()));
    let benign = render_with(|metadata, config| sink.apply(metadata, config, BENIGN_VALUE));

    assert_same_request_sequence(&benign, &rendered);
    assert!(
        rendered.contains(INJECTION_MARKER),
        "the {sink:?} sink should keep the payload as escaped text: {rendered}"
    );
}

/// A split page puts the subcommand's composite name in a `.BR` cross-reference.
#[test]
fn split_subcommand_cross_reference_cannot_inject_requests() {
    let benign = render_split(|metadata, _| {
        metadata.subcommands = vec![subcommand(metadata, BENIGN_VALUE)];
    });
    let rendered = render_split(|metadata, _| {
        metadata.subcommands = vec![subcommand(metadata, &injection_payload())];
    });

    assert_same_request_sequence(&benign, &rendered);
    assert!(
        benign.contains(".BR test-app-value (1),\n"),
        "the benign twin should place the name in the cross-reference: {benign}"
    );
    assert!(
        rendered.contains(INJECTION_MARKER),
        "the cross-reference should keep the payload as escaped text: {rendered}"
    );
}

/// Metadata whose every rendered field carries `payload`.
///
/// The whole page is rendered as one case so no sink is left untested by
/// accident, and so the snapshot pins the encoded form of each one.
fn adversarial_metadata<'a>(text: impl Into<RawText<'a>>) -> LocalizedDocMetadata {
    let payload = text.into().as_str();
    let mut metadata = make_test_metadata(default_headings(), payload, payload);
    metadata.bin_name = Some(payload.to_owned());
    metadata.synopsis = Some(payload.to_owned());
    metadata.sections.headings = LocalizedHeadings {
        name: payload.to_owned(),
        synopsis: payload.to_owned(),
        description: payload.to_owned(),
        options: payload.to_owned(),
        environment: payload.to_owned(),
        files: payload.to_owned(),
        precedence: payload.to_owned(),
        exit_status: payload.to_owned(),
        examples: payload.to_owned(),
        see_also: payload.to_owned(),
        commands: payload.to_owned(),
    };
    metadata.sections.discovery = Some(LocalizedConfigDiscoveryMeta {
        formats: vec![ConfigFormat::Toml],
        search_paths: vec![LocalizedPathPattern {
            pattern: payload.to_owned(),
            note: Some(payload.to_owned()),
        }],
        override_flag_long: None,
        override_env: None,
        xdg_compliant: true,
    });
    metadata.sections.precedence = Some(LocalizedPrecedenceMeta {
        order: vec![SourceKind::Defaults, SourceKind::Cli],
        rationale: Some(payload.to_owned()),
    });
    metadata.sections.examples = vec![LocalizedExample {
        title: Some(payload.to_owned()),
        code: payload.to_owned(),
        body: Some(payload.to_owned()),
    }];
    metadata.sections.links = vec![LocalizedLink {
        text: Some(payload.to_owned()),
        uri: format!("https://example.invalid/{payload}"),
    }];
    metadata.fields = vec![adversarial_field(payload)];
    metadata.subcommands = vec![subcommand(&metadata, payload)];
    metadata
}

/// A field whose every rendered facet carries the payload.
fn adversarial_field<'a>(text: impl Into<RawText<'a>>) -> LocalizedFieldMetadata {
    let payload = text.into().as_str();
    LocalizedFieldMetadata {
        name: "mode".to_owned(),
        help: payload.to_owned(),
        long_help: Some(payload.to_owned()),
        value: Some(ValueType::Enum {
            variants: vec![payload.to_owned()],
        }),
        default: Some(DefaultValue {
            display: payload.to_owned(),
        }),
        required: false,
        deprecated: Some(LocalizedDeprecation {
            note: payload.to_owned(),
        }),
        cli: Some(CliMetadata {
            long: Some(payload.to_owned()),
            short: Some('"'),
            value_name: Some(payload.to_owned()),
            multiple: false,
            takes_value: true,
            value_optional: false,
            possible_values: vec![payload.to_owned()],
            hide_in_help: false,
            positional: None,
        }),
        env: Some(EnvMetadata {
            var_name: payload.to_owned(),
        }),
        file: Some(FileMetadata {
            key_path: payload.to_owned(),
        }),
        examples: vec![],
        links: vec![],
        notes: vec![],
    }
}

/// Configuration whose title-header fields all carry `payload`.
fn adversarial_config<'a>(text: impl Into<RawText<'a>>) -> RoffConfig {
    let payload = text.into().as_str();
    RoffConfig {
        date: Some(payload.to_owned()),
        source: Some(payload.to_owned()),
        manual: Some(payload.to_owned()),
        ..RoffConfig::default()
    }
}

/// Renders the whole adversarial page for the given value.
fn adversarial_page<'a>(text: impl Into<RawText<'a>>) -> String {
    let value = text.into().as_str();
    generate_to_string(&adversarial_metadata(value), &adversarial_config(value))
}

#[test]
fn every_sink_together_cannot_inject_requests() {
    let rendered = adversarial_page(&injection_payload());

    assert_same_request_sequence(&adversarial_page(BENIGN_VALUE), &rendered);
    assert!(
        rendered.contains(INJECTION_MARKER),
        "the payload should survive as escaped text: {rendered}"
    );
}

#[test]
fn adversarial_page_snapshot() {
    assert_snapshot!(
        "adversarial_roff_page",
        adversarial_page(&injection_payload())
    );
}
