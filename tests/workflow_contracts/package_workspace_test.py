"""Contract for verifying workspace archives in one Cargo run.

``make package-workspace`` is the pull-request packaging gate. Between
releases a `cargo package` verification resolves a crate's siblings from the
registry at the requirement version, and the published sibling lacks API the
workspace has since gained (#414, #761). Staging every publishable member in
one Cargo invocation instead builds each packaged crate against its packaged
siblings, from a fresh temporary target directory.

Both halves are pinned here: the CI step that runs it on every pull request
and both platforms, and the Make target behind that step. Naming only one
would let the other move out from under the gate.

The text assertions are joined by a behavioural regression test that runs the
real target against the isolated workspace in
``tests/fixtures/package_workspace``. Its five members mirror the publish
list, but no registry holds version 9.9.9, so verification can pass only by
resolving each packaged sibling from the archives the target stages. Removing
the export either dependent crate imports makes the verification fail with
E0432, which is the same-version API drift the gate exists to catch.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import dataclasses
import os
import shlex
import shutil
import subprocess
import sys
import typing as typ
from pathlib import Path

import pytest
import tomllib
from makefile_support import recipe_lines
from workflow_reading import read_workflows, workflow_jobs

REPOSITORY_ROOT: typ.Final[Path] = Path(__file__).resolve().parents[2]
WORKFLOWS: typ.Final[Path] = REPOSITORY_ROOT / ".github" / "workflows"
MAKEFILE_PATH: typ.Final[Path] = REPOSITORY_ROOT / "Makefile"
LADING_PATH: typ.Final[Path] = REPOSITORY_ROOT / "lading.toml"
FIXTURE_WORKSPACE: typ.Final[Path] = (
    REPOSITORY_ROOT / "tests" / "fixtures" / "package_workspace"
)

#: The synthetic version the fixture workspace declares.
FIXTURE_VERSION: typ.Final[str] = "9.9.9"

#: How long one packaging run may take. A cold compile-admission queue can
#: stall the five tiny verification builds for minutes; hosted CI runs them in
#: seconds. The bound still stops a hung Cargo call.
PACKAGE_TIMEOUT_SECONDS: typ.Final[int] = 1800

#: The job and step that run the pull-request verification.
BUILD_TEST_JOB: typ.Final[str] = "build-test"
VERIFY_STEP: typ.Final[str] = "Verify workspace packages"

#: The Make target the step calls.
VERIFY_TARGET: typ.Final[str] = "package-workspace"

#: The registry the packaging names explicitly. `ortho_config_test_helpers`
#: restricts its publishable registries, so the invocation must name one
#: every sibling's manifest accepts.
PACKAGING_REGISTRY: typ.Final[str] = "crates-io"

#: Flags that would defeat the verification if they appeared.
DEFEAT_FLAGS: typ.Final[frozenset[str]] = frozenset(
    {"--no-verify", "--list", "-l"}
)


def _build_test_job() -> dict[str, object]:
    """Return the parsed ``build-test`` job from the read workflows."""
    jobs = {
        name: job
        for document in read_workflows(WORKFLOWS).values()
        for name, job in workflow_jobs(document).items()
    }
    job = jobs.get(BUILD_TEST_JOB)
    assert isinstance(job, dict), f"no workflow declares a {BUILD_TEST_JOB!r} job"
    return job


def _verify_step() -> dict[str, object]:
    """Return the single ``Verify workspace packages`` step."""
    raw_steps = _build_test_job().get("steps")
    steps: list[object] = raw_steps if isinstance(raw_steps, list) else []
    matches = [
        step
        for step in steps
        if isinstance(step, dict) and step.get("name") == VERIFY_STEP
    ]
    assert len(matches) == 1, (
        f"expected one {VERIFY_STEP!r} step in {BUILD_TEST_JOB!r}, found "
        f"{len(matches)}"
    )
    return matches[0]


def _package_command() -> list[str]:
    """Return the ``cargo package`` tokens from the verified recipe.

    The recipe joins its lines with backslash continuations and indents the
    wrapped lines, so both are normalised before tokenising.
    """
    makefile = MAKEFILE_PATH.read_text(encoding="utf-8")
    recipe = " ".join(recipe_lines(makefile, VERIFY_TARGET))
    assert recipe, f"the Makefile defines no {VERIFY_TARGET!r} recipe"
    return shlex.split(recipe.replace("\\", " "))


def test_the_step_runs_on_every_platform_and_pull_request() -> None:
    """Each leg of ``build-test`` verifies packages, unconditionally.

    A condition on the step would let a pull request, or the Windows leg,
    skip the verification that this contract exists to guarantee.
    """
    step = _verify_step()
    assert "if" not in step, (
        f"the {VERIFY_STEP!r} step is conditional: {step.get('if')!r}"
    )
    assert step.get("run") == f"make {VERIFY_TARGET}", (
        f"the {VERIFY_STEP!r} step runs {step.get('run')!r}, not make "
        f"{VERIFY_TARGET!r}"
    )


def test_the_target_packages_the_publish_order_without_verifying_shortcuts() -> None:
    """The target packages every publishable member, as one Cargo run.

    Selecting fewer crates would verify a subset; ``--no-verify`` or a
    listing flag would produce archives without building them.
    """
    tokens = _package_command()
    cargo_index = tokens.index("$(CARGO)")
    package_index = tokens.index("package", cargo_index)
    tail = tokens[package_index:]
    assert package_index == cargo_index + 1, (
        f"$(CARGO) is not immediately followed by `package`: {tokens}"
    )
    assert not (set(tail) & DEFEAT_FLAGS), (
        f"the recipe passes a flag that defeats verification: {tokens}"
    )
    assert tail[tail.index("--registry") + 1] == PACKAGING_REGISTRY, (
        f"the recipe does not name the {PACKAGING_REGISTRY!r} registry: {tokens}"
    )
    assert "--locked" in tail, f"the recipe does not pass --locked: {tokens}"
    order = tomllib.loads(LADING_PATH.read_text(encoding="utf-8"))["publish"]["order"]
    selected = [tail[i + 1] for i, token in enumerate(tail) if token == "-p"]
    assert selected == order, (
        f"the target packages {selected}, not the lading publish order {order}"
    )


def test_the_target_uses_a_fresh_temporary_target_directory() -> None:
    """A reused target directory can mask a changed export.

    A sibling that keeps the same version makes a stale staged archive look
    current, so each run needs its own directory, removed on exit.
    """
    makefile = MAKEFILE_PATH.read_text(encoding="utf-8")
    recipe = " ".join(recipe_lines(makefile, VERIFY_TARGET))
    assert "mktemp -d" in recipe, "the target does not create a fresh staging directory"
    assert "trap" in recipe and "rm -rf" in recipe, (
        "the target does not remove its staging directory on exit"
    )
    assert '--target-dir "$$staging"' in recipe, (
        "the packaging does not use the temporary staging directory"
    )


@pytest.fixture(name="package_make")
def package_make_fixture() -> str:
    """Return the make executable for the behavioural tests.

    The recipe is POSIX shell and the fixture is a real Cargo workspace, so
    the behavioural cases skip only when the host cannot run them. The text
    contracts above still run everywhere.
    """
    if sys.platform == "win32":
        pytest.skip("the package-workspace recipe is a POSIX shell recipe")
    make = shutil.which("make")
    if make is None:
        pytest.skip("make is not available in this environment")
    if shutil.which("cargo") is None:
        pytest.skip("cargo is not available in this environment")
    return make


def _copy_fixture_workspace(tmp_path: Path) -> Path:
    """Copy the tracked fixture workspace into *tmp_path* and return the copy.

    Parameters
    ----------
    tmp_path : Path
        The test's temporary directory.

    Returns
    -------
    Path
        The writable workspace copy that the target runs in.
    """
    destination = tmp_path / "package_workspace"
    shutil.copytree(FIXTURE_WORKSPACE, destination)
    return destination


def _run_package_workspace(
    make: str, workspace: Path
) -> subprocess.CompletedProcess[str]:
    """Run the repository's ``package-workspace`` target against *workspace*.

    ``CARGO_NET_OFFLINE`` keeps the fixture independent of any registry, and
    ``CARGO_TERM_COLOR`` makes the diagnostics the assertions read plain text.
    The outer Make's job-server variables are removed so the nested run does
    not inherit them.

    Parameters
    ----------
    make : str
        The resolved make executable.
    workspace : Path
        The workspace copy to package.

    Returns
    -------
    subprocess.CompletedProcess
        The finished make process with both streams captured as text.
    """
    environment = {
        **os.environ,
        "CARGO_NET_OFFLINE": "true",
        "CARGO_TERM_COLOR": "never",
    }
    for variable in ("MAKEFLAGS", "MFLAGS", "CARGO_TARGET_DIR"):
        environment.pop(variable, None)
    return subprocess.run(  # noqa: S603 - resolved executable, fixed argv, no shell.
        [
            make,
            "--no-print-directory",
            "--file",
            str(MAKEFILE_PATH),
            VERIFY_TARGET,
        ],
        cwd=workspace,
        env=environment,
        capture_output=True,
        text=True,
        check=False,
        timeout=PACKAGE_TIMEOUT_SECONDS,
    )


def test_the_fixture_workspace_mirrors_the_publish_order() -> None:
    """The fixture must name the crates the target selects.

    The target passes one ``-p`` per publishable member. A fixture that drifts
    from the publish order would fail packaging for the wrong reason.
    """
    order = tomllib.loads(LADING_PATH.read_text(encoding="utf-8"))["publish"]["order"]
    manifest = tomllib.loads(
        (FIXTURE_WORKSPACE / "Cargo.toml").read_text(encoding="utf-8")
    )
    assert manifest["workspace"]["members"] == order, (
        f"the fixture members {manifest['workspace']['members']} do not match "
        f"the publish order {order}"
    )


def test_the_target_verifies_new_exports_from_staged_siblings(
    package_make: str, tmp_path: Path
) -> None:
    """Same-version exports between packaged siblings verify successfully.

    No registry holds version 9.9.9 of these crates, so the dependent crates
    can compile only against the sibling archives staged in Cargo's temporary
    registry. Reaching both dependent verifications proves the staged siblings
    carry the new export.
    """
    workspace = _copy_fixture_workspace(tmp_path)
    completed = _run_package_workspace(package_make, workspace)
    output = completed.stdout + completed.stderr
    assert completed.returncode == 0, f"package-workspace failed:\n{output}"
    for dependent in ("ortho_config", "cargo-orthohelp"):
        assert f"Verifying {dependent} v{FIXTURE_VERSION}" in output, (
            f"Cargo did not verify {dependent} against its packaged siblings:\n"
            f"{output}"
        )


@dataclasses.dataclass(frozen=True)
class ExportRemoval:
    """One required export removed from the fixture for a negative control.

    Attributes
    ----------
    relative_path : str
        The fixture source file that carries the export.
    removed : str
        The exact text that provides the export.
    replacement : str
        The text that replaces it.
    dependent : str
        The crate whose verification must fail.
    unresolved : str
        The import path the E0432 diagnostic must name.
    """

    relative_path: str
    removed: str
    replacement: str
    dependent: str
    unresolved: str


#: Each case removes one required export: the macro export the facade imports,
#: then the facade re-export the CLI imports.
EXPORT_REMOVALS: typ.Final[tuple[ExportRemoval, ...]] = (
    ExportRemoval(
        relative_path="ortho_config_macros/src/lib.rs",
        removed='pub fn new_export() -> &\'static str {\n    "new"\n}\n',
        replacement="// The new export is missing from this packaged sibling.\n",
        dependent="ortho_config",
        unresolved="ortho_config_macros::new_export",
    ),
    ExportRemoval(
        relative_path="ortho_config/src/lib.rs",
        removed="pub use ortho_config_macros::new_export;\n\n",
        replacement="",
        dependent="cargo-orthohelp",
        unresolved="ortho_config::new_export",
    ),
)

#: The case IDs, in the order of :data:`EXPORT_REMOVALS`.
EXPORT_REMOVAL_IDS: typ.Final[tuple[str, ...]] = (
    "macros-to-facade",
    "facade-to-cli",
)


@pytest.mark.parametrize("case", EXPORT_REMOVALS, ids=EXPORT_REMOVAL_IDS)
def test_the_target_rejects_a_missing_export_between_packaged_siblings(
    package_make: str,
    tmp_path: Path,
    case: ExportRemoval,
) -> None:
    """Removing either required export fails verification with E0432.

    The failure must occur while Cargo verifies the dependent crate against
    the staged sibling archive, and must name the unresolved import, not fail
    earlier for an unrelated packaging reason.
    """
    workspace = _copy_fixture_workspace(tmp_path)
    source = workspace / case.relative_path
    original = source.read_text(encoding="utf-8")
    assert case.removed in original, (
        f"fixture {case.relative_path} no longer holds: {original!r}"
    )
    source.write_text(
        original.replace(case.removed, case.replacement), encoding="utf-8"
    )

    completed = _run_package_workspace(package_make, workspace)
    output = completed.stdout + completed.stderr
    assert completed.returncode != 0, (
        f"package-workspace passed without the required export:\n{output}"
    )
    assert f"Verifying {case.dependent} v{FIXTURE_VERSION}" in output, (
        f"expected failure while verifying {case.dependent}:\n{output}"
    )
    assert "error[E0432]" in output, (
        f"expected an E0432 unresolved import:\n{output}"
    )
    assert case.unresolved in output, (
        f"expected the diagnostic to name {case.unresolved!r}:\n{output}"
    )
