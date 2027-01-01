//! Documented examples whose contract is their output for fixed arguments.
//!
//! Each entry needs no fixture files or environment, so the table states the
//! whole contract: the arguments a reader would pass and the output the
//! surrounding prose or transcript promises.

use anyhow::{Context, Result, ensure};

use crate::documentation_examples::documented_example;
use crate::workspace::{ExampleId, ExampleWorkspace};

/// A documented example whose contract is its standard output for fixed
/// arguments, with no fixture files or environment.
pub(super) struct SimpleRun {
    id: &'static str,
    args: &'static [&'static str],
    stdout: &'static str,
}

/// The candidate line `guide-hermetic-discovery` prints.
///
/// The example's selector is fully qualified, and a fully qualified path
/// differs by platform: discovery anchors an incomplete one to the injected
/// working directory, so the guide pins the drive explicitly on Windows.
#[cfg(windows)]
const HERMETIC_DISCOVERY_CANDIDATE: &str = "candidate=C:\\srv\\acme\\server.toml\n";

/// The candidate line `guide-hermetic-discovery` prints.
#[cfg(not(windows))]
const HERMETIC_DISCOVERY_CANDIDATE: &str = "candidate=/srv/acme/server.toml\n";

/// Simple runs, in guide order. The expected output is the value the
/// surrounding prose promises, or the transcript beside the example.
const SIMPLE_RUNS: &[SimpleRun] = &[
    SimpleRun {
        id: "readme-main",
        args: &["--host", "0.0.0.0", "--port", "3000"],
        stdout: "Listening on 0.0.0.0:3000\n",
    },
    SimpleRun {
        id: "guide-first-cli",
        args: &[
            "--host",
            "0.0.0.0",
            "--port",
            "3000",
            "--log-level",
            "debug",
        ],
        stdout: "host=0.0.0.0 port=3000 log_level=debug\n",
    },
    SimpleRun {
        id: "guide-discovery",
        args: &[],
        stdout: "port=8080\n",
    },
    SimpleRun {
        id: "guide-scoped-discovery",
        args: &[],
        stdout: "port=8080\n",
    },
    SimpleRun {
        id: "guide-load-first-outcomes",
        args: &[],
        stdout: "discovery=absent\n",
    },
    SimpleRun {
        id: "guide-subcommand",
        args: &["serve", "--port", "3000"],
        stdout: "port=Some(3000)\n",
    },
    SimpleRun {
        id: "guide-clap-only-parse",
        args: &["--format", "json"],
        stdout: "format=Some(\"json\")\n",
    },
    SimpleRun {
        id: "guide-clap-error-matrix",
        args: &[],
        stdout: "translated=14 display_only=3\n",
    },
    SimpleRun {
        id: "guide-nested-requirements",
        args: &[],
        stdout: "missing=database.host\n",
    },
    SimpleRun {
        id: "guide-scoped-schema",
        args: &[],
        stdout: "fields=1 nested=true ancestors=0\n",
    },
    SimpleRun {
        id: "guide-localization",
        args: &[],
        stdout: "verbose=true\n",
    },
    SimpleRun {
        id: "guide-locale-resolver",
        args: &[],
        stdout: "",
    },
    SimpleRun {
        id: "guide-hermetic-discovery",
        args: &[],
        stdout: HERMETIC_DISCOVERY_CANDIDATE,
    },
    SimpleRun {
        id: "guide-source-aware-load",
        args: &[],
        stdout: "port=9000\n",
    },
    SimpleRun {
        id: "guide-injected-working-directory",
        args: &[],
        stdout: "port=9000\n",
    },
    SimpleRun {
        id: "guide-compose-layers-with-sources",
        args: &[],
        stdout: "composition=ready\n",
    },
    SimpleRun {
        id: "guide-csv-env-with-source",
        args: &[],
        stdout: "host=localhost tags=[\"one\", \"two\"]\n",
    },
    SimpleRun {
        id: "guide-csv-env-value-parser",
        args: &[],
        stdout: "flag=true jobs=1\nrejected=flag\n",
    },
    SimpleRun {
        id: "guide-subcommand-merge-sources",
        args: &[],
        stdout: "port=Some(9000)\n",
    },
    SimpleRun {
        id: "guide-selected-subcommand-sources",
        args: &[],
        stdout: "",
    },
    SimpleRun {
        id: "guide-subcommand-sources",
        args: &[],
        stdout: "port=Some(9000)\n",
    },
    SimpleRun {
        id: "guide-orthohelp-metadata",
        args: &[],
        stdout: "field=host\n",
    },
    SimpleRun {
        id: "guide-output-metadata",
        args: &[],
        stdout: "supports_json=Some(true) stdout=Some(Data) classes=[\"success\", \"usage\"] codes=[\"0=success\", \"2=usage\"]\n",
    },
    SimpleRun {
        id: "guide-profile-redaction",
        args: &["--token", "live-token"],
        stdout: "loaded region=eu-west\npublished token default=None\n",
    },
    SimpleRun {
        id: "guide-behaviour-metadata",
        args: &[],
        stdout: "mutation=Some(Delete) bypass=Some(\"--force\")\n",
    },
    SimpleRun {
        id: "guide-renderer-metadata",
        args: &[],
        stdout: "machine=Some(true) stdout=Some(Structured) fields=[\"error_code\"]\n",
    },
    SimpleRun {
        id: "api-guide-policy-report-constructors",
        args: &[],
        stdout: "",
    },
    SimpleRun {
        id: "api-guide-output-policy",
        args: &[],
        stdout: "",
    },
    SimpleRun {
        id: "api-guide-exit-codes-policy",
        args: &[],
        stdout: "",
    },
    SimpleRun {
        id: "api-guide-exit-diagnostics-policy",
        args: &[],
        stdout: "",
    },
    SimpleRun {
        id: "api-guide-global-options-policy",
        args: &[],
        stdout: "",
    },
    SimpleRun {
        id: "api-guide-per-rule-levels",
        args: &[],
        stdout: "",
    },
    SimpleRun {
        id: "api-guide-agent-context-constructor",
        args: &[],
        stdout: "",
    },
];

/// Examples whose expected output is the published transcript fence beside them.
///
/// The document is loaded rather than restated here: a copy would let the
/// published transcript and the tested text drift apart.
const PUBLISHED_TRANSCRIPTS: &[(&str, &str)] = &[
    ("guide-skill-validation", "guide-skill-validation-output"),
    (
        "guide-localization-isolation",
        "guide-localization-isolation-output",
    ),
];

/// Runs every [`SimpleRun`] and every published transcript against the built workspace.
pub(super) fn assert_simple_runs(workspace: &mut ExampleWorkspace) -> Result<()> {
    SIMPLE_RUNS
        .iter()
        .try_for_each(|run| assert_simple_run(workspace, run))?;
    PUBLISHED_TRANSCRIPTS
        .iter()
        .try_for_each(|(id, transcript)| assert_published_transcript(workspace, id, transcript))
}

/// Asserts one example's stdout against the transcript fence published beside it.
fn assert_published_transcript(
    workspace: &mut ExampleWorkspace,
    id: &'static str,
    transcript: &str,
) -> Result<()> {
    let published = documented_example(transcript)?;
    let actual = run_stdout(workspace, id, &[])?;
    ensure!(
        actual == published.body,
        "{id} stdout differed from the published transcript: \
         expected {:?}, got {actual:?}",
        published.body
    );
    Ok(())
}

/// Runs one [`SimpleRun`] and asserts its standard output.
fn assert_simple_run(workspace: &mut ExampleWorkspace, run: &SimpleRun) -> Result<()> {
    let SimpleRun { id, args, stdout } = run;
    let actual = run_stdout(workspace, id, args)?;
    ensure!(
        actual == *stdout,
        "{id} stdout differed: expected {stdout:?}, got {actual:?}"
    );
    Ok(())
}

/// Runs one built example and returns its standard output.
fn run_stdout(workspace: &mut ExampleWorkspace, id: &'static str, args: &[&str]) -> Result<String> {
    let output = workspace.run(ExampleId(id), args.iter())?;
    ensure!(
        output.status.success(),
        "{id} failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).with_context(|| format!("{id} stdout is UTF-8"))
}
