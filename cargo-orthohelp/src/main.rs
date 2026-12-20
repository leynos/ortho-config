//! CLI entrypoint for `cargo-orthohelp`.
//!
//! The binary accepts Cargo's external-subcommand dispatch shape through
//! [`cli::Cli`], then delegates to the metadata, locale, cache, bridge, and
//! output modules to build localized documentation artefacts.

pub mod agent_context;
mod bridge;
mod bridge_observability;
mod cache;
mod cli;
#[cfg(test)]
mod cli_test_support;
mod error;
mod fs_helpers;
mod generation;
mod hex;
mod ir;
mod locale;
mod metadata;
#[cfg(feature = "metrics")]
mod metrics_recorder;
mod output;
pub mod policy;
pub mod powershell;
pub mod roff;
mod root_type;
pub mod schema;
mod summary_locale;
#[cfg(test)]
mod test_support;
use crate::bridge::BridgeConfig;
use crate::cache::CacheKey;
use crate::cli::{Args, CargoSubcommand, Cli, OutputFormat};
use crate::error::OrthohelpError;
use crate::generation::{
    GenerationContext, build_agent_context_localizer_if_requested, build_powershell_config,
    default_out_dir, generate_agent_context_if_requested, generate_ir, generate_man,
    generate_powershell, localize_docs_if_requested, resolve_out_dir,
};
use crate::metadata::PackageSelection;
use crate::schema::{DocMetadata, ORTHO_DOCS_IR_VERSION};
use clap::parser::ValueSource;
use clap::{CommandFactory, Error as ClapError, FromArgMatches, error::ErrorKind};
use std::io::Write;
use tracing_subscriber::EnvFilter;

fn main() -> Result<(), OrthohelpError> {
    init_tracing();
    // The `metrics` facade discards updates until a recorder is installed, so
    // the CLI installs its export path before it can emit any counter.
    #[cfg(feature = "metrics")]
    metrics_recorder::install();
    let (cli, format_was_explicit) = match parse_cli() {
        Ok(parsed) => parsed,
        Err(error) => exit_for_clap_error(&error),
    };
    run(cli, format_was_explicit)
}

/// Installs the environment-filtered formatter when no global tracing subscriber exists.
///
/// Initialization failure is intentionally non-fatal because another embedding context
/// may already own the process-wide subscriber.
fn init_tracing() {
    let _result = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .try_init();
}

/// Parses `clap` arguments and records whether `--format` came explicitly from the command line.
///
/// The explicitness bit lets policy-only mode distinguish its default format from a
/// caller-requested generation format.
fn parse_cli() -> Result<(Cli, bool), ClapError> {
    let matches = Cli::command().try_get_matches()?;
    let cli = Cli::from_arg_matches(&matches)?;
    let format_was_explicit = matches
        .subcommand_matches("orthohelp")
        .is_some_and(|sub| sub.value_source("format") == Some(ValueSource::CommandLine));
    Ok((cli, format_was_explicit))
}

/// Preserves `clap`'s exit code, adding Cargo invocation guidance for dispatch mistakes.
///
/// Errors other than unknown arguments and a missing subcommand use `clap`'s own exit path.
fn exit_for_clap_error(error: &ClapError) -> ! {
    let kind = error.kind();
    let exit_code = error.exit_code();
    if matches!(
        kind,
        ErrorKind::UnknownArgument | ErrorKind::MissingSubcommand
    ) {
        drop(write_augmented_clap_error(error));
        std::process::exit(exit_code);
    }
    error.exit();
}

/// Writes `clap`'s diagnostic and the Cargo external-subcommand invocation hint to stderr.
///
/// A write failure is returned to the caller, which keeps the original Clap exit status.
fn write_augmented_clap_error(error: &ClapError) -> std::io::Result<()> {
    let mut stderr = std::io::stderr().lock();
    write!(stderr, "{error}")?;
    writeln!(
        stderr,
        "note: invoke this tool via `cargo orthohelp` or as `cargo-orthohelp orthohelp [OPTIONS]`"
    )
}

/// Runs the agent-native policy check when requested and reports whether the
/// generator pipeline should be skipped (Decision D11's `--format` rule).
fn run_policy_check_if_requested(
    args: &Args,
    metadata: &cargo_metadata::Metadata,
    format_was_explicit: bool,
) -> Result<bool, OrthohelpError> {
    if !args.check_agent_native {
        return Ok(false);
    }
    let out_dir = args
        .out_dir
        .clone()
        .unwrap_or_else(|| default_out_dir(&metadata.target_directory));
    let package = metadata::select_policy_package(metadata, args)?;
    policy::check::run_policy_check(package, args.policy_mode.map(Into::into), &out_dir)?;
    Ok(!format_was_explicit)
}

/// Runs policy checking, bridge discovery, localization, and the requested output writers.
///
/// An enabled policy-only request may return after its report is written; otherwise the
/// selected format controls which IR, man-page, and `PowerShell` artefacts are generated.
/// Failures from each stage propagate as `OrthohelpError` and stop later output work.
fn run(cli: Cli, format_was_explicit: bool) -> Result<(), OrthohelpError> {
    let Cli {
        command: CargoSubcommand::Orthohelp(args),
    } = cli;
    log_dispatched();

    let metadata = metadata::load_metadata()?;
    if run_policy_check_if_requested(&args, &metadata, format_was_explicit)? {
        return Ok(());
    }
    let selection = metadata::select_package(&metadata, &args)?;

    let out_dir = resolve_out_dir(args.out_dir.clone(), &selection);

    let fingerprint = cache::fingerprint_package(&selection.package_root)?;
    let lockfile_hash = cache::lockfile_fingerprint(&metadata.workspace_root)?;
    let cache_key = CacheKey {
        fingerprint,
        root_type: selection.root_type.clone(),
        tool_version: env!("CARGO_PKG_VERSION").to_owned(),
        ir_version: ORTHO_DOCS_IR_VERSION.to_owned(),
        lockfile_hash,
    };

    let paths = bridge::prepare_cache(&selection, &cache_key);
    let config = build_bridge_config(&selection, &metadata.workspace_root);

    let should_use_cache = args.cache.should_cache;
    let should_skip_build = args.cache.should_skip_build;
    let ir_json = bridge::load_or_build_ir(&config, &paths, should_use_cache, should_skip_build)?;
    // Project at the pipeline entry so handwritten or cached metadata receives
    // the same disclosure boundary as derive-generated metadata. Rendering and
    // agent-context conversion consume this sanitized tree. `ir::localize_doc`
    // projects again at its own public boundary for direct library callers;
    // that second pass is idempotent and this early one is what the other
    // consumers rely on.
    let doc_metadata: DocMetadata =
        serde_json::from_str::<DocMetadata>(&ir_json)?.into_redacted_for_output();

    let should_generate_ir = matches!(args.format, OutputFormat::Ir | OutputFormat::All);
    let should_generate_man = matches!(args.format, OutputFormat::Man | OutputFormat::All);
    let should_generate_ps = matches!(args.format, OutputFormat::Ps | OutputFormat::All);
    let should_generate_localized_docs =
        should_generate_ir || should_generate_man || should_generate_ps;

    let summary_localizer = build_agent_context_localizer_if_requested(&args, &selection);
    let generation_context = GenerationContext {
        selection: &selection,
        doc_metadata: &doc_metadata,
        out_dir: &out_dir,
        summary_localizer: summary_localizer.as_ref(),
    };

    let locales = if should_generate_localized_docs {
        locale::resolve_locales(&args, &selection)?
    } else {
        Vec::new()
    };

    let localized_docs = localize_docs_if_requested(
        should_generate_localized_docs,
        &generation_context,
        &locales,
    )?;

    let powershell = should_generate_ps
        .then(|| build_powershell_config(&args, &selection, &doc_metadata, &out_dir));
    // The combined format must reject invalid names before any renderer writes.
    powershell
        .as_ref()
        .map(|ps_config| ps_config.validate_names(&localized_docs))
        .transpose()
        .map_err(|error| OrthohelpError::Message(error.to_string()))?;
    generate_agent_context_if_requested(&args, &generation_context)?;
    if should_generate_ir {
        generate_ir(&localized_docs, &out_dir)?;
    }

    if should_generate_man {
        generate_man(&localized_docs, &out_dir, &args.man)?;
    }

    if let Some(ps_config) = &powershell {
        generate_powershell(&localized_docs, ps_config)?;
    }

    Ok(())
}

/// Report that the binary ran as a Cargo external subcommand.
///
/// Kept out of [`run`] so that function holds a single `tracing` call: when a
/// dependent crate enables `tracing`'s `log` bridge, Cargo's feature
/// unification expands every event into a branch ladder that inflates a
/// complexity score measured after macro expansion.
fn log_dispatched() {
    tracing::debug!("cargo-orthohelp dispatched via Cargo external-subcommand");
}

/// Copies the selected package identity and dependency details into bridge-owned config.
fn build_bridge_config(
    selection: &PackageSelection,
    workspace_root: &camino::Utf8Path,
) -> BridgeConfig {
    BridgeConfig {
        workspace_root: workspace_root.to_path_buf(),
        package_root: selection.package_root.clone(),
        package_name: selection.package_name.clone(),
        root_type: selection.root_type.clone(),
        ortho_config_dependency: selection.ortho_config_dependency.clone(),
    }
}
