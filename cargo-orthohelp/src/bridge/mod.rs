//! Ephemeral bridge build pipeline for `cargo-orthohelp`.

use camino::Utf8PathBuf;
use cap_std::ambient_authority;
use cap_std::fs_utf8::{Dir, OpenOptions};
use std::fmt::Write as FmtWrite;
use std::io::Write;
use std::process::Command;
use std::time::Instant;

use crate::bridge_observability as observability;
use crate::cache::CacheKey;
use crate::error::OrthohelpError;
use crate::ir_input::IrInput;
use crate::metadata::{OrthoConfigDependency, PackageSelection};
#[path = "../bridge_build.rs"]
mod bridge_build;

#[path = "../bridge_build_environment.rs"]
mod bridge_build_environment;

mod cache_lookup;

#[path = "../bridge_execution.rs"]
mod execution;

mod ir_cache;

mod telemetry;

#[cfg(feature = "metrics")]
mod telemetry_metrics;

#[path = "../bridge_workspace.rs"]
mod workspace;

use bridge_build_environment::BuildEnvironment;
use cache_lookup::lookup_cached_ir;
use execution::run_bridge;
use ir_cache::{PublishOutcome, PublishStage, write_ir_cache};
use workspace::BridgeWorkspace;

/// Stable IR cache identity and Cargo-owned compiler state.
pub struct BridgeCache {
    /// Directory containing the cached IR and private invocation directories.
    pub cache_dir: Utf8PathBuf,
    /// Cargo-resolved target shared across fingerprints and invocations.
    pub target_dir: Utf8PathBuf,
    /// Stable cached IR JSON path.
    pub ir_path: Utf8PathBuf,
}

/// Private generated crate paths for exactly one invocation.
pub struct BridgePaths {
    /// Root directory of the invocation-owned bridge crate.
    pub bridge_dir: Utf8PathBuf,
    /// Path to its generated `Cargo.toml`.
    pub manifest_path: Utf8PathBuf,
    /// Independently selected Cargo target directory for build artefacts.
    pub target_dir: Utf8PathBuf,
    /// Invocation-specific target name that avoids workspace artifact collisions.
    pub binary_name: String,
}

/// Inputs needed to generate the bridge crate source.
pub struct BridgeConfig {
    /// Workspace owning the dependency lockfile used to seed private builds.
    pub workspace_root: Utf8PathBuf,
    /// Root directory of the target package.
    pub package_root: Utf8PathBuf,
    /// Cargo package name of the target crate.
    pub package_name: String,
    /// Normalized root type path for the config.
    pub root_type: String,
    /// `ortho_config` dependency metadata for the bridge.
    pub ortho_config_dependency: OrthoConfigDependency,
}

/// Constructs bridge paths for the provided cache key.
pub fn prepare_cache(selection: &PackageSelection, cache_key: &CacheKey) -> BridgeCache {
    let cache_key_hash = cache_key.hash();
    let cache_dir = selection
        .target_directory
        .join("orthohelp")
        .join(cache_key_hash);
    BridgeCache {
        ir_path: cache_dir.join("ir.json"),
        cache_dir,
        target_dir: selection.target_directory.clone(),
    }
}

/// Loads cached IR or builds the bridge to produce fresh IR JSON.
pub fn load_or_build_ir(
    config: &BridgeConfig,
    paths: &BridgeCache,
    should_use_cache: bool,
    should_skip_build: bool,
) -> Result<IrInput, OrthohelpError> {
    let span = tracing::info_span!(
        "bridge_ir_load_or_build",
        operation = "bridge_ir_load_or_build"
    );
    span.in_scope(|| load_or_build_ir_inner(config, paths, should_use_cache, should_skip_build))
}

/// Apply the cache policy and otherwise build, without owning the span.
fn load_or_build_ir_inner(
    config: &BridgeConfig,
    paths: &BridgeCache,
    should_use_cache: bool,
    should_skip_build: bool,
) -> Result<IrInput, OrthohelpError> {
    if should_use_cache || should_skip_build {
        if let Some(cached) = lookup_cached_ir(paths)? {
            return Ok(IrInput::Cached(cached));
        }
        if should_skip_build {
            return Err(OrthohelpError::MissingCache(paths.ir_path.clone()));
        }
    }
    build_ir(config, paths).map(IrInput::Generated)
}

/// Build the bridge, run it for fresh IR, and publish that IR to the cache.
fn build_ir(config: &BridgeConfig, paths: &BridgeCache) -> Result<String, OrthohelpError> {
    let workspace = BridgeWorkspace::new(paths, &config.package_root)?;
    stage_bridge_sources(&workspace, config)?;
    let executable = build_bridge_executable(&workspace.paths)?;
    let ir_json = run_bridge(&executable)?;
    publish_ir_cache(paths, &ir_json)?;

    Ok(ir_json)
}

/// Lay out the private bridge crate: its directories, lockfile, manifest and entry point.
fn stage_bridge_sources(
    workspace: &BridgeWorkspace,
    config: &BridgeConfig,
) -> Result<(), OrthohelpError> {
    ensure_bridge_layout(&workspace.paths)?;
    workspace.seed_lockfile(config)?;
    write_bridge_manifest(config, &workspace.paths)?;
    write_bridge_main(config, &workspace.paths)
}

/// Build the private bridge crate and snapshot its executable.
fn build_bridge_executable(paths: &BridgePaths) -> Result<Utf8PathBuf, OrthohelpError> {
    let environment = BuildEnvironment::from_process();
    bridge_build::build_and_snapshot(
        &mut build_bridge_command(paths, &environment),
        &paths.target_dir,
        &paths.bridge_dir.join("run"),
        &paths.binary_name,
    )
}

/// Publish generated IR and record the outcome at the orchestration boundary.
///
/// The cache unit reports what it did; naming the outcome in tracing and
/// metrics belongs here, where the bridge workflow owns its observability
/// policy.
fn publish_ir_cache(paths: &BridgeCache, ir_json: &str) -> Result<(), OrthohelpError> {
    let started = Instant::now();
    match write_ir_cache(paths, ir_json) {
        Ok(outcome) => {
            record_publish_success(outcome, ir_json.len(), started);
            Ok(())
        }
        Err(error) => {
            record_publish_failure(error.stage(), started);
            Err(error.into_source())
        }
    }
}

/// Observability event name shared by every publish outcome.
const PUBLISH_EVENT: &str = "bridge_ir_cache_publish";

/// Record a successful publish without adding unbounded labels.
fn record_publish_success(outcome: PublishOutcome, written: usize, started: Instant) {
    match outcome {
        PublishOutcome::Unchanged => {
            observability::completed(PUBLISH_EVENT, "unchanged", started);
            telemetry::ir_cache_unchanged();
            #[cfg(feature = "metrics")]
            record_publish_metric(telemetry_metrics::CacheOutcome::Unchanged);
        }
        PublishOutcome::Updated => {
            observability::completed(PUBLISH_EVENT, "updated", started);
            telemetry::ir_cache_write(written);
            #[cfg(feature = "metrics")]
            record_publish_metric(telemetry_metrics::CacheOutcome::Updated);
        }
    }
}

/// Record a failed publish without exposing paths, keys, or error text.
fn record_publish_failure(stage: PublishStage, started: Instant) {
    match stage {
        PublishStage::Read => {
            observability::failed(PUBLISH_EVENT, "read_failed", started);
            #[cfg(feature = "metrics")]
            record_publish_metric(telemetry_metrics::CacheOutcome::ReadFailed);
        }
        PublishStage::Write => {
            observability::failed(PUBLISH_EVENT, "write_failed", started);
            #[cfg(feature = "metrics")]
            record_publish_metric(telemetry_metrics::CacheOutcome::WriteFailed);
        }
    }
}

/// Count one publish outcome under the metric's `Publish` operation.
#[cfg(feature = "metrics")]
fn record_publish_metric(outcome: telemetry_metrics::CacheOutcome) {
    telemetry_metrics::record_cache_event(telemetry_metrics::CacheOperation::Publish, outcome);
}

/// Creates the bridge crate directory tree (bridge root and `src/`) if absent.
fn ensure_bridge_layout(paths: &BridgePaths) -> Result<(), OrthohelpError> {
    Dir::create_ambient_dir_all(&paths.bridge_dir, ambient_authority()).map_err(|io_err| {
        OrthohelpError::Io {
            path: paths.bridge_dir.clone(),
            source: io_err,
        }
    })?;
    let dir = open_bridge_dir(paths)?;
    ensure_bridge_src(&dir, paths)?;
    Ok(())
}

/// Appends the `ortho_config` dependency line to the bridge manifest.
fn append_ortho_config_dependency(
    manifest: &mut String,
    dependency: &OrthoConfigDependency,
) -> Result<(), OrthohelpError> {
    let render = match &dependency.path {
        Some(path) => writeln!(
            manifest,
            "ortho_config = {{ path = {:?}, version = \"{}\" }}",
            path.as_str(),
            dependency.requirement,
        ),
        None => writeln!(manifest, "ortho_config = \"{}\"", dependency.requirement),
    };
    render.map_err(|_| OrthohelpError::Message("failed to render bridge manifest".to_owned()))
}

/// Generates and writes the ephemeral bridge `Cargo.toml`.
fn write_bridge_manifest(config: &BridgeConfig, paths: &BridgePaths) -> Result<(), OrthohelpError> {
    let mut manifest = format!(
        concat!(
            "[package]\n",
            "name = \"orthohelp_bridge\"\n",
            "version = \"0.1.0\"\n",
            "edition = \"2024\"\n",
            "autobins = false\n",
            "publish = false\n",
            "\n",
            "[[bin]]\n",
            "name = {:?}\n",
            "path = \"src/main.rs\"\n",
            "\n",
            "[workspace]\n",
            "\n",
            "[dependencies]\n",
            "serde_json = \"1\"\n",
        ),
        paths.binary_name
    );

    writeln!(
        manifest,
        "{} = {{ path = {:?} }}",
        config.package_name,
        config.package_root.as_str()
    )
    .map_err(|_| OrthohelpError::Message("failed to render bridge manifest".to_owned()))?;

    append_ortho_config_dependency(&mut manifest, &config.ortho_config_dependency)?;

    let mut file = open_bridge_file(paths, "Cargo.toml", &paths.manifest_path)?;
    file.write_all(manifest.as_bytes())
        .map_err(|io_err| OrthohelpError::Io {
            path: paths.manifest_path.clone(),
            source: io_err,
        })?;
    Ok(())
}

/// Generates and writes `src/main.rs` for the ephemeral bridge crate.
fn write_bridge_main(config: &BridgeConfig, paths: &BridgePaths) -> Result<(), OrthohelpError> {
    let content = format!(
        concat!(
            "use ortho_config::docs::OrthoConfigDocs;\n",
            "\n",
            "fn main() -> Result<(), Box<dyn std::error::Error>> {{\n",
            "    let metadata = <{} as OrthoConfigDocs>::get_doc_metadata()\n",
            "        .into_redacted_for_output();\n",
            "    serde_json::to_writer(std::io::stdout(), &metadata)?;\n",
            "    Ok(())\n",
            "}}\n",
        ),
        config.root_type
    );

    let src_dir = paths.bridge_dir.join("src");
    let dir = Dir::open_ambient_dir(&src_dir, ambient_authority()).map_err(|io_err| {
        OrthohelpError::Io {
            path: src_dir.clone(),
            source: io_err,
        }
    })?;
    let main_rs = src_dir.join("main.rs");
    let mut file = dir
        .open_with(
            "main.rs",
            OpenOptions::new().write(true).create(true).truncate(true),
        )
        .map_err(|io_err| OrthohelpError::Io {
            path: main_rs.clone(),
            source: io_err,
        })?;
    file.write_all(content.as_bytes())
        .map_err(|io_err| OrthohelpError::Io {
            path: main_rs,
            source: io_err,
        })?;
    Ok(())
}

/// Build with the caller's wrapper, job, warning, and instrumentation policy.
///
/// Cargo resolves configuration from the original working directory. Keeping
/// the compiler flags also lets compatible dependency fingerprints be reused.
fn build_bridge_command(paths: &BridgePaths, environment: &BuildEnvironment) -> Command {
    let mut command = Command::new("cargo");
    command
        .args(["build", "--message-format=json"])
        .arg("--bin")
        .arg(&paths.binary_name)
        .arg("--manifest-path")
        .arg(paths.manifest_path.as_str())
        .arg("--target-dir")
        .arg(paths.target_dir.as_str());
    environment.apply(&mut command);
    command
}

/// Opens the bridge root directory using cap-std ambient authority.
fn open_bridge_dir(paths: &BridgePaths) -> Result<Dir, OrthohelpError> {
    Dir::open_ambient_dir(&paths.bridge_dir, ambient_authority()).map_err(|io_err| {
        OrthohelpError::Io {
            path: paths.bridge_dir.clone(),
            source: io_err,
        }
    })
}

/// Creates the `src/` subdirectory inside the bridge root if it does not
/// already exist.
fn ensure_bridge_src(dir: &Dir, paths: &BridgePaths) -> Result<(), OrthohelpError> {
    dir.create_dir_all("src")
        .map_err(|io_err| OrthohelpError::Io {
            path: paths.bridge_dir.clone(),
            source: io_err,
        })
}

/// Opens a file inside the bridge root for writing, creating or truncating it.
fn open_bridge_file(
    paths: &BridgePaths,
    relative: &str,
    path: &Utf8PathBuf,
) -> Result<cap_std::fs_utf8::File, OrthohelpError> {
    let dir = open_bridge_dir(paths)?;
    dir.open_with(
        relative,
        OpenOptions::new().write(true).create(true).truncate(true),
    )
    .map_err(|io_err| OrthohelpError::Io {
        path: path.clone(),
        source: io_err,
    })
}

#[cfg(test)]
#[path = "../tests.rs"]
mod tests;

#[cfg(test)]
#[path = "ir_cache_proptests.rs"]
mod ir_cache_proptests;

#[cfg(all(test, feature = "metrics"))]
#[path = "telemetry_metrics_tests.rs"]
mod telemetry_metrics_tests;
