//! Cargo helpers owned by the identifier-artefact integration test.
//!
//! The fixture uses a private target nested under Cargo's configured target
//! directory so its clean operations cannot delete workspace test binaries.
//! Cargo still uses the default shared package cache.
//!
//! The private target is stable across runs, not a per-run temporary directory.
//! The phases that must force a rebuild start with [`clean_fixture`], so the
//! fixture package and its build script are rebuilt and report their output
//! directory; what the stable target preserves is the dependency build beneath
//! them. The warm phase deliberately does *not* clean: its contract is that a
//! warm build leaves the emitted artefact alone. A per-run target rebuilt
//! `ortho_config`, its macros, Clap and Serde from cold on every invocation, so
//! every phase paid a full dependency build; the fixed target makes only the
//! first phase pay it. That alone does not attribute an earlier envelope
//! exhaustion — the failing run discarded the child's output, this target
//! compiles with `--all-features` while the fixture uses its default features,
//! and both share Cargo's package cache — but it is the recurring cost the
//! fixed target removes, and the retained diagnostic tail now names a
//! compile-admission wait instead of leaving the failure silent. Only
//! `orthohelp_fixture` itself is cleaned between phases, which is what the
//! test's warm-build claim is about.
//!
//! A stable target is also shared state. nextest's `boundary_packaging` group
//! and the test's `#[serial]` attribute coordinate tests inside one runner, but
//! neither excludes a second test process — another `cargo test` run, a
//! `make test`, or a nextest invocation for another target — from interleaving
//! its own `cargo clean -p orthohelp_fixture` with this process's build or
//! artefact read. [`FixtureCargo`] therefore holds an exclusive lease file
//! inside the target for the whole test, from discovery until the fixture is
//! dropped; see [`fixture_cargo`].
//!
//! The lease has to outlive an interrupted build as well as its holder. Each
//! nested Cargo invocation inherits a duplicate of the lease handle as its
//! standard input, so the lock stays held while Cargo itself is still running.
//! A helper that dies abruptly therefore cannot hand the target to a
//! replacement process before Cargo exits; Cargo's own children are removed by
//! the helper's supervisor-tree teardown. See [`fixture_cargo`] and the lease
//! module.

#[path = "identifier_artefact_cargo_messages.rs"]
mod cargo_messages;
#[cfg(test)]
#[path = "identifier_artefact_cargo_messages_property_tests.rs"]
mod cargo_messages_property_tests;
// The descendant snapshot exists only where the parent has to remove a tree
// the helper left behind; Windows relies on the helper's Job Object.
#[cfg(unix)]
#[path = "identifier_artefact_descendants.rs"]
mod descendants;
#[path = "identifier_artefact_fixture_build.rs"]
mod fixture_build;
#[cfg(test)]
#[path = "identifier_artefact_fixture_tests.rs"]
mod fixture_tests;
#[path = "identifier_artefact_lease.rs"]
pub(super) mod lease;
#[path = "identifier_artefact_telemetry.rs"]
mod telemetry;

#[cfg(unix)]
pub(super) use self::descendants::{DescendantGuard, snapshot_descendants};
pub(super) use self::fixture_build::{artefact, artefact_path, build_fixture, clean_fixture};
pub(super) use self::lease::{TargetLease, acquire, is_lease_busy};

use self::telemetry::TelemetrySink;
use super::{cargo_environment, process_runner, scenario};
use anyhow::{Context, Result, ensure};
use cap_std::{ambient_authority, fs::Dir};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CACHEDIR_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n# For information about cache directory tags see https://bford.info/cachedir/\n";

/// Names the fixture's private Cargo target.
///
/// Nested under the workspace target so `cargo clean` of the workspace removes
/// it, and named so consecutive runs reuse the dependency build.
const TARGET_DIRECTORY_NAME: &str = "identifier-artefact-target";

/// The fixture package and its private target, before the cross-process lease.
///
/// Discovery runs `cargo metadata`, which only reads the workspace and creates
/// nothing, so it is safe to perform while another test process holds the
/// lease. Splitting discovery from [`FixtureLocation::lease`] lets a
/// regression observe that a second process has reached the target and is
/// blocked on the lease, rather than merely slow to start, and keeps every
/// write to the target behind the lease.
#[derive(Clone)]
pub(super) struct FixtureLocation {
    repository: PathBuf,
    target_directory: PathBuf,
    package_id: String,
}

impl FixtureLocation {
    /// The private target this location will lease.
    ///
    /// Reading the path creates nothing; a regression uses it to observe a
    /// helper's target without being the process that leases it.
    pub(super) fn target_directory(&self) -> &Path {
        &self.target_directory
    }

    /// Take the whole-test lease on the private target and build the fixture.
    ///
    /// The lease waits until every other leaseholder has released the target,
    /// so a concurrent test process cannot interleave its
    /// `cargo clean -p orthohelp_fixture` with this test's build or artefact
    /// read. [`serial_test`] and nextest's process group cannot provide this:
    /// they coordinate one runner's tests, and `#[serial]` is a thread lock
    /// inside one process.
    ///
    /// `deadline` is the envelope captured before discovery, so metadata, this
    /// wait and every later build share the one allowance nextest grants the
    /// test. Starting a second envelope here would leave the total unbounded:
    /// discovery's 30 second cap and the wait's full remainder could add up
    /// past nextest's per-test ceiling, and the test would be killed before
    /// the wait could name itself.
    ///
    /// `telemetry` is supplied by the caller rather than read from the
    /// environment here, so the fixture build has one explicit sink and a
    /// regression can drive the record format without mutating the process
    /// environment.
    pub(super) fn lease(
        self,
        deadline: Instant,
        telemetry: Option<TelemetrySink>,
    ) -> Result<FixtureCargo> {
        self.lease_until(deadline, deadline, telemetry)
    }

    /// Lease the target, waiting no longer than `wait` for it.
    ///
    /// A helper's parent waits only [`HELPER_STARTUP`] for the helper to report
    /// that it holds the lease, so a helper that spends the whole scenario
    /// allowance queueing for a target another process holds is killed before
    /// it can say why. Capping only the wait keeps the build envelope intact:
    /// once the lease is held, `deadline` still governs every nested build.
    ///
    /// [`HELPER_STARTUP`]: super::identifier_artefact_lease_support::HELPER_STARTUP
    pub(super) fn lease_within(
        self,
        deadline: Instant,
        wait: Duration,
        telemetry: Option<TelemetrySink>,
    ) -> Result<FixtureCargo> {
        self.lease_until(deadline.min(Instant::now() + wait), deadline, telemetry)
    }

    /// Acquire with the wait bound and carry the build envelope separately.
    ///
    /// Keeping the two instants distinct is the point: [`acquire`] names the
    /// wait in its timeout diagnostic, while the returned fixture's
    /// `deadline` bounds every later build.
    fn lease_until(
        self,
        wait_until: Instant,
        deadline: Instant,
        telemetry: Option<TelemetrySink>,
    ) -> Result<FixtureCargo> {
        let lease = acquire(&self.target_directory, wait_until)?;
        prepare_target(&self.target_directory)?;
        Ok(FixtureCargo::from_location(
            self,
            deadline,
            telemetry,
            LeaseSource::Held(lease),
        ))
    }

    /// Build the fixture around a lease the parent already holds.
    ///
    /// The helper receives a duplicate of the parent's handle as standard
    /// input and passes the same handle to its nested Cargo. The parent keeps
    /// its own handle until teardown is confirmed, so the target stays
    /// reserved even if the helper or its Cargo exits first.
    pub(super) fn adopt_inherited(
        self,
        deadline: Instant,
        telemetry: Option<TelemetrySink>,
    ) -> Result<FixtureCargo> {
        prepare_target(&self.target_directory)?;
        Ok(FixtureCargo::from_location(
            self,
            deadline,
            telemetry,
            LeaseSource::Inherited,
        ))
    }
}

/// Mark the private target as Cargo cache output.
///
/// This is the one write discovery must not perform. The lease creates the
/// target and this call tags it, both after the lease is held, so a second
/// process cannot prepare the same directory beside this one.
fn prepare_target(target: &Path) -> Result<()> {
    Dir::open_ambient_dir(target, ambient_authority())
        .context("open the private Cargo target")?
        .write("CACHEDIR.TAG", CACHEDIR_TAG.as_bytes())
        .context("write Cargo cache-directory tag")
}

/// How a fixture holds the target lease.
enum LeaseSource {
    /// The fixture opened and locked the lease file itself.
    Held(TargetLease),
    /// The parent holds the lease and passed a duplicate on standard input.
    Inherited,
}

impl LeaseSource {
    /// A handle for a nested Cargo child to inherit.
    fn inherited_handle(&self) -> Result<Stdio> {
        match self {
            Self::Held(lease) => lease.inherited_handle(),
            Self::Inherited => Ok(Stdio::inherit()),
        }
    }
}

/// Describes the fixture's private Cargo target and scenario deadline.
///
/// Holding this value holds the target's cross-process lease; the field is
/// never read because the kernel does the work when the handle closes.
pub(super) struct FixtureCargo {
    repository: PathBuf,
    target_directory: PathBuf,
    package_id: String,
    deadline: Instant,
    telemetry: Option<TelemetrySink>,
    lease: LeaseSource,
}

impl FixtureCargo {
    /// Assemble the fixture from its located pieces and lease source.
    fn from_location(
        location: FixtureLocation,
        deadline: Instant,
        telemetry: Option<TelemetrySink>,
        lease: LeaseSource,
    ) -> Self {
        Self {
            repository: location.repository,
            target_directory: location.target_directory,
            package_id: location.package_id,
            deadline,
            telemetry,
            lease,
        }
    }

    /// The phase telemetry sink, when the evidence run asked for one.
    const fn telemetry(&self) -> Option<&TelemetrySink> {
        self.telemetry.as_ref()
    }

    /// A duplicate of the lease handle for a nested Cargo child to inherit.
    ///
    /// Cargo keeps the target leased for as long as it lives, so an interrupted
    /// helper cannot release the target to a replacement process before the
    /// build it started has stopped.
    pub(super) fn inherited_lease(&self) -> Result<Stdio> {
        self.lease.inherited_handle()
    }

    fn bounded_policy(
        &self,
        policy: process_runner::Policy,
        operation: &str,
    ) -> Result<process_runner::Policy> {
        let remaining = scenario::remaining(self.deadline)
            .with_context(|| format!("{operation}: scenario deadline elapsed"))?;
        Ok(policy.bounded_by(remaining))
    }
}

/// Discover the fixture package and take the whole-test lease on its target.
///
/// The target directory is stable across runs; its dependencies stay warm while
/// each rebuilding phase's [`clean_fixture`] forces the fixture package itself
/// to rebuild. The returned value owns the lease file handle, so the target
/// stays reserved until the test drops it or ends.
pub(super) fn fixture_cargo() -> Result<FixtureCargo> {
    let deadline = scenario::deadline();
    let telemetry = TelemetrySink::from_environment()?;
    locate_fixture(deadline)?.lease(deadline, telemetry)
}

/// Discover the fixture package and locate its private Cargo target.
///
/// This is the half of [`fixture_cargo`] that is safe to run concurrently with
/// another process's lease: it only reads workspace metadata and returns the
/// path the lease will create. Nothing is created or written here, so a second
/// process can run discovery while the first holds the lease without either
/// touching the target.
///
/// `deadline` is the test's whole envelope, and this call is already charged
/// to it. Discovery is capped at 30 seconds; the lease wait that follows takes
/// what is left, so the two cannot together outlast nextest's per-test
/// allowance.
pub(super) fn locate_fixture(deadline: Instant) -> Result<FixtureLocation> {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .context("find fixture workspace")?
        .to_path_buf();
    let mut command = discovery_command(&repository);
    locate_fixture_with(deadline, repository, &mut command)
}

/// The arguments every discovery resolve uses.
///
/// `--no-deps` keeps the resolve to this workspace, so discovery cannot be
/// slowed by, or fail on, a dependency's metadata. Discovery needs only the
/// workspace's target directory and the fixture package's identifier.
const DISCOVERY_ARGS: [&str; 4] = ["metadata", "--offline", "--no-deps", "--format-version=1"];

/// Build the discovery command with its closed environment.
///
/// The command is built here rather than inside [`locate_fixture_with`] so the
/// read-only regression can hand the same process and environment a fresh
/// target directory: discovery's process and environment are the boundary that
/// regression needs to substitute, and keeping them in one place means the
/// regression cannot pass with an argument list the real path does not use.
fn discovery_command(repository: &Path) -> Command {
    let mut command = Command::new("cargo");
    // Frozen before `apply`, so a reader of this file sees offline mode set
    // ahead of the call it cannot follow (Concordat NC-007).
    command.arg("--frozen");
    cargo_environment::CargoEnvironment::metadata().apply(&mut command);
    command.args(DISCOVERY_ARGS).current_dir(repository);
    command
}

/// Run an already-built discovery command and read the fixture's location.
///
/// Separated from [`locate_fixture`] so the command and its environment are a
/// parameter. This is still the whole discovery path — the child runs, its
/// status is checked, and its JSON is parsed — not just the metadata reading
/// that [`location_from_metadata`] performs.
fn locate_fixture_with(
    deadline: Instant,
    repository: PathBuf,
    command: &mut Command,
) -> Result<FixtureLocation> {
    let remaining =
        scenario::remaining(deadline).context("discover Cargo target for identifier artefact")?;
    let output = process_runner::run_with_policy(
        command,
        process_runner::Operation("discover Cargo target for identifier artefact"),
        process_runner::Policy::discovery().bounded_by(remaining),
    )?;
    ensure!(
        output.status.success(),
        "Cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: Value =
        serde_json::from_slice(&output.stdout).context("parse Cargo fixture metadata")?;
    location_from_metadata(repository, &metadata)
}

/// Build the fixture location from parsed metadata, reading only.
///
/// Kept separate from the command so a regression can hand it a fresh target
/// path and observe that discovery creates neither the directory nor its tag.
fn location_from_metadata(repository: PathBuf, metadata: &Value) -> Result<FixtureLocation> {
    let workspace_target = metadata
        .get("target_directory")
        .and_then(Value::as_str)
        .context("Cargo metadata omitted its target directory")?;
    let packages = metadata
        .get("packages")
        .and_then(Value::as_array)
        .context("Cargo metadata omitted its workspace packages")?;
    let package_id = packages
        .iter()
        .find(|package| package.get("name").and_then(Value::as_str) == Some("orthohelp_fixture"))
        .and_then(|package| package.get("id"))
        .and_then(Value::as_str)
        .context("Cargo metadata omitted orthohelp_fixture's package id")?;
    Ok(FixtureLocation {
        repository,
        target_directory: private_target(Path::new(workspace_target)),
        package_id: package_id.to_owned(),
    })
}

/// The fixture's private target, nested under the workspace target.
///
/// A pure path computation: the directory is created by the lease, not here,
/// so discovery can run beside another leaseholder without writing.
pub(super) fn private_target(workspace_target: &Path) -> PathBuf {
    workspace_target.join(TARGET_DIRECTORY_NAME)
}
