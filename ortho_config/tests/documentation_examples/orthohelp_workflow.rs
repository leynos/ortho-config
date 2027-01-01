//! Compile, snapshot, and supervise the documented Cargo subcommand workflow.

use anyhow::{Context, Result};
use cap_std::{ambient_authority, fs::Dir};
use std::path::Path;
use std::process::Output;
#[path = "scenario.rs"]
mod scenario;

use crate::{
    build_state::BuildState,
    cargo_runner,
    process_runner::{self, Operation, Policy},
};

/// The arguments and child-only variables of one documented CLI invocation.
///
/// Grouping them keeps [`run_orthohelp`]'s parameter list readable and lets a
/// caller share one value across repeated runs, such as a cold and a warm
/// cache probe with the same flags.
#[derive(Clone, Copy)]
pub(super) struct OrthohelpInvocation<'a> {
    /// The flags passed after the `orthohelp` subcommand.
    pub(super) args: &'a [&'a str],
    /// Variables added to the child only, leaving the test process untouched.
    pub(super) environment: &'a [(&'a str, &'a str)],
}

impl<'a> OrthohelpInvocation<'a> {
    /// Pair the subcommand flags with the variables added to the child.
    pub(super) const fn new(args: &'a [&'a str], environment: &'a [(&'a str, &'a str)]) -> Self {
        Self { args, environment }
    }
}

/// Snapshot Cargo's supplied CLI executable, then run
/// `cargo orthohelp <args> --out-dir <destination>` through Cargo's
/// external-subcommand dispatch and return its captured output.
///
/// The invocation's `environment` adds variables for the child only, so a test
/// can, for example, raise the CLI's own log filter without changing the test
/// process. The integration target belongs to cargo-orthohelp, so Cargo has
/// already built this executable before tests begin. Never rebuild a
/// parent-owned executable while another test may be running it (notably on
/// Windows). The caller judges the exit status and streams.
pub(super) fn run_orthohelp(
    repository: &Path,
    executable: &Path,
    invocation: OrthohelpInvocation<'_>,
    destination: &Path,
) -> Result<Output> {
    let deadline = scenario::deadline();
    let state = repository.join("target/documentation-workspaces");
    Dir::create_ambient_dir_all(&state, ambient_authority())?;
    let owner = tempfile::Builder::new()
        .prefix("orthohelp-")
        .tempdir_in(state)?;
    let private_bin = owner.path().join("executables");
    snapshot_cli(executable, &private_bin)?;
    BuildState::with_owned_state(
        repository,
        deadline,
        |_cache, target, operation_deadline| {
            // The command invokes Cargo for metadata and the generated bridge, so
            // this is build infrastructure rather than a sanitized example binary.
            let mut command = cargo_runner::prepare_cargo_command_for_target_before(
                repository,
                owner.path(),
                target,
                deadline,
            )?;
            let inherited_path = std::env::var_os("PATH");
            let path = cargo_runner::cargo_dispatch_path(&private_bin, inherited_path.as_deref())?;
            command
                .env("CARGO_NET_OFFLINE", "true")
                .env("PATH", path)
                .envs(invocation.environment.iter().copied())
                .arg("orthohelp")
                .args(invocation.args)
                .arg("--out-dir")
                .arg(destination);
            scenario::ensure_before(operation_deadline)?;
            process_runner::run_with_policy(
                &mut command,
                Operation("run documented cargo-orthohelp flow"),
                Policy::build().bounded_until(operation_deadline),
            )
            .map_err(|error| {
                if process_runner::deadline_exceeded(&error) {
                    error.context("documented cargo-orthohelp build deadline expired")
                } else if process_runner::cleanup_incomplete(&error) {
                    error.context("documented cargo-orthohelp cleanup was not confirmed")
                } else {
                    error.context("documented cargo-orthohelp subprocess failed")
                }
            })
        },
    )
}

/// Open the directory holding `executable` and name the file within it.
fn open_executable_directory(executable: &Path) -> Result<(Dir, &std::ffi::OsStr)> {
    let directory = executable
        .parent()
        .context("Cargo executable has no directory")?;
    let binary_name = executable
        .file_name()
        .context("Cargo executable has no filename")?;
    Ok((
        Dir::open_ambient_dir(directory, ambient_authority())?,
        binary_name,
    ))
}

/// Copy a Cargo-owned executable without rebuilding its shared output path.
fn snapshot_cli(executable: &Path, private_bin: &Path) -> Result<()> {
    let (source, binary_name) = open_executable_directory(executable)?;
    Dir::create_ambient_dir_all(private_bin, ambient_authority())?;
    let snapshot = Dir::open_ambient_dir(private_bin, ambient_authority())?;
    source.copy(binary_name, &snapshot, binary_name)?;
    Ok(())
}
