"""Behavioural regression tests for ``make package-workspace``.

These tests run the real target against the isolated workspace in
``tests/fixtures/package_workspace``. Its five members mirror ``lading.toml``'s
publish order at version 9.9.9, which no registry holds, so verification can
pass only by resolving each packaged sibling from the archives the target
stages. Removing either export a dependent crate imports makes verification
fail with E0432, the same-version API drift the gate exists to catch.

A separate case runs the target twice with a Cargo stand-in to show each run
gets a fresh staging directory that exists for the Cargo call and is removed on
exit. The text contracts that pin the workflow step and recipe live in
``package_workspace_test.py``.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import dataclasses
import shutil
import subprocess
import sys
import typing as typ
from pathlib import Path

import pytest
from package_workspace_support import (
    FIXTURE_VERSION,
    MAKEFILE_PATH,
    VERIFY_TARGET,
    copy_fixture_workspace,
    make_environment,
    run_package_workspace,
)


@pytest.fixture(name="make_executable")
def make_executable_fixture() -> str:
    """Return the make executable for the behavioural tests.

    The recipe is POSIX shell, so the behavioural cases skip on hosts that
    cannot run it. The text contracts still run everywhere.
    """
    if sys.platform == "win32":
        pytest.skip("the package-workspace recipe is a POSIX shell recipe")
    make = shutil.which("make")
    if make is None:
        pytest.skip("make is not available in this environment")
    return make


@pytest.fixture(name="package_make")
def package_make_fixture(make_executable: str) -> str:
    """Return the make executable for tests that run real Cargo packaging."""
    if shutil.which("cargo") is None:
        pytest.skip("cargo is not available in this environment")
    return make_executable


#: Stands in for Cargo in the staging tests. It records whether the
#: ``--target-dir`` directory already exists when the target invokes it, so a
#: test can tell the staging directory was created before the call and removed
#: after it, without running a build.
STAND_IN_CARGO: typ.Final[str] = """#!/bin/sh
previous=
target=
for argument in "$@"; do
    if [ "$previous" = "--target-dir" ]; then
        target=$argument
    fi
    previous=$argument
done
state=missing
if [ -n "$target" ] && [ -d "$target" ]; then
    state=present
fi
printf '%s %s\\n' "$state" "$target" >> "$CARGO_INVOCATIONS"
exit 0
"""


def test_the_target_verifies_new_exports_from_staged_siblings(
    package_make: str, tmp_path: Path
) -> None:
    """Same-version exports between packaged siblings verify successfully.

    No registry holds version 9.9.9 of these crates, so the dependent crates
    can compile only against the sibling archives staged in Cargo's temporary
    registry. Reaching both dependent verifications proves the staged siblings
    carry the new export.
    """
    workspace = copy_fixture_workspace(tmp_path)
    completed = run_package_workspace(package_make, workspace)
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
    workspace = copy_fixture_workspace(tmp_path)
    source = workspace / case.relative_path
    original = source.read_text(encoding="utf-8")
    assert case.removed in original, (
        f"fixture {case.relative_path} no longer holds: {original!r}"
    )
    source.write_text(
        original.replace(case.removed, case.replacement), encoding="utf-8"
    )

    completed = run_package_workspace(package_make, workspace)
    output = completed.stdout + completed.stderr
    assert completed.returncode != 0, (
        f"package-workspace passed without the required export:\n{output}"
    )
    assert f"Verifying {case.dependent} v{FIXTURE_VERSION}" in output, (
        f"expected failure while verifying {case.dependent}:\n{output}"
    )
    assert "error[E0432]" in output, f"expected an E0432 unresolved import:\n{output}"
    assert case.unresolved in output, (
        f"expected the diagnostic to name {case.unresolved!r}:\n{output}"
    )


def _stage_directory_observations(
    make: str, workspace: Path, tmp_path: Path
) -> list[tuple[str, Path]]:
    """Run the target twice with a Cargo stand-in and report what it saw.

    Each run gets its own scratch ``TMPDIR``, so any staging directory the
    recipe leaves behind is observable. The stand-in records whether the
    ``--target-dir`` existed at invocation.

    Parameters
    ----------
    make : str
        The resolved make executable.
    workspace : Path
        The fixture workspace copy the target runs in.
    tmp_path : Path
        The test's temporary directory.

    Returns
    -------
    list[tuple[str, Path]]
        One ``(state, target_dir)`` pair per invocation, in run order.
    """
    stand_in = tmp_path / "cargo"
    stand_in.write_text(STAND_IN_CARGO, encoding="utf-8")
    stand_in.chmod(0o755)
    invocations = tmp_path / "invocations"
    scratch = tmp_path / "scratch"
    scratch.mkdir()
    environment = {**make_environment(), "CARGO_INVOCATIONS": str(invocations)}
    environment["TMPDIR"] = str(scratch)
    for _run in range(2):
        completed = subprocess.run(  # noqa: S603 - resolved executable, fixed argv.
            [
                make,
                "--no-print-directory",
                "--file",
                str(MAKEFILE_PATH),
                VERIFY_TARGET,
                f"CARGO={stand_in}",
            ],
            cwd=workspace,
            env=environment,
            capture_output=True,
            text=True,
            check=False,
            timeout=60,
        )
        output = completed.stdout + completed.stderr
        assert completed.returncode == 0, f"package-workspace failed:\n{output}"
        leftovers = list(scratch.iterdir())
        assert leftovers == [], (
            f"the target left its staging directory behind: {leftovers}"
        )
    observations: list[tuple[str, Path]] = []
    for line in invocations.read_text(encoding="utf-8").splitlines():
        state, _, target = line.partition(" ")
        observations.append((state, Path(target)))
    return observations


def test_each_run_stages_in_a_fresh_directory_removed_on_exit(
    make_executable: str, tmp_path: Path
) -> None:
    """Every run gets a new staging directory, present during and gone after.

    Reusing a staging directory lets Cargo's cached staged sibling hide a
    changed export, so two runs must never share one, and the trap must leave
    nothing behind in the temporary root.
    """
    workspace = copy_fixture_workspace(tmp_path)
    observations = _stage_directory_observations(make_executable, workspace, tmp_path)
    assert len(observations) == 2, (
        f"expected one Cargo invocation per run, saw {observations}"
    )
    for state, target in observations:
        assert state == "present", f"no staging directory when Cargo ran: {target}"
        assert not target.exists(), f"staging directory survived the run: {target}"
    first, second = observations[0][1], observations[1][1]
    assert first != second, f"two runs reused the same staging directory: {first}"
    scratch = tmp_path / "scratch"
    for target in (first, second):
        assert target.parent == scratch or scratch in target.parents, (
            f"staging directory {target} is outside the run's TMPDIR {scratch}"
        )
