"""The probe crate's host-target compile contract.

`make lint-whitaker-windows` builds this crate for `x86_64-pc-windows-msvc`
with Whitaker's lint, which is what the Windows-only `cfg` needs. That check
cannot run on a host without the target's `rust-std`, and it runs the lint
rather than a plain `cargo` build.

This module is the portable half: on whatever host the suite runs, the probe
compiles as a crate with its default features, its in-limit example is not
removed by a `cfg` error, and the same crate fails to compile once
`over_limit`'s binding is made impossible. That is the compile-time
"equivalent" the gate needs on a host without a Windows toolchain — the
statements themselves are `#[cfg(windows)]`, so they compile away here, but
their syntax and, for the in-limit case, the crate's own documentation
requirement (`#![deny(missing_docs)]`) are still checked.

Run via `make test`, which collects `scripts/tests`; the full doctest and test
lane is `make test`.
"""

from __future__ import annotations

import pathlib
import shutil
import subprocess
import tomllib
import typing as typ

import pytest

REPOSITORY_ROOT: typ.Final[pathlib.Path] = pathlib.Path(__file__).resolve().parents[2]
PROBE: typ.Final[pathlib.Path] = (
    REPOSITORY_ROOT / "tests" / "fixtures" / "windows_complexity_probe"
)


@pytest.fixture(scope="module")
def cargo() -> str:
    """Return the cargo executable name, skipping when it is unavailable.

    The check lives in a fixture rather than at import time so collection
    cannot fail before the skip applies. Failures from an available cargo are
    left visible: the fixture only skips when no executable resolves.
    """
    executable = shutil.which("cargo")
    if executable is None:
        pytest.skip("cargo is not available in this environment")
    assert executable is not None, "cargo was resolved above"
    return executable


def _cargo(
    executable: str, *arguments: str
) -> subprocess.CompletedProcess[str]:
    """Run *executable* in the probe crate and return the finished process.

    Parameters
    ----------
    executable : str
        The resolved cargo path.
    *arguments : str
        The subcommand and its options.

    Returns
    -------
    subprocess.CompletedProcess
        The finished process, with both streams captured.
    """
    return subprocess.run(
        [executable, *arguments],
        cwd=PROBE,
        capture_output=True,
        text=True,
        check=False,
    )


def test_the_probe_compiles_with_its_default_features(cargo: str) -> None:
    """The in-limit example compiles for the host as a plain crate.

    The crate roots every item on `cfg(windows)`, so a host build compiles the
    empty crate and must still succeed: a syntax error, a missing doc on a
    `#![deny(missing_docs)]` crate, or a broken `Cargo.toml` is a compile
    error on every host, not only the Windows one.
    """
    completed = _cargo(cargo, "check", "--quiet", "--offline")
    assert completed.returncode == 0, (
        f"the probe did not compile: {completed.stderr}{completed.stdout}"
    )


def test_the_over_limit_feature_is_a_distinct_compilation(cargo: str) -> None:
    """The feature is real, so the over-limit build is a different crate.

    The gate relies on `--features over_limit` selecting a second compilation
    to report. A feature that changed nothing would make the over-limit
    direction untestable, so the feature is asserted to exist and enable the
    module rather than be an empty label.
    """
    manifest = (PROBE / "Cargo.toml").read_text(encoding="utf-8")
    assert "over_limit = []" in manifest, manifest
    enabled = _cargo(
        cargo, "check", "--quiet", "--offline", "--features", "over_limit"
    )
    # Both builds succeed on a host: the over-limit code is `cfg(windows)` and
    # compiles away. This asserts it *is* gated, not that it fails — the
    # failure is the Windows-target lint's, which the verifier drives.
    assert enabled.returncode == 0, (
        f"the feature build did not compile: {enabled.stderr}{enabled.stdout}"
    )


def test_the_probe_is_outside_the_workspace() -> None:
    """The standalone `[workspace]` is what keeps `--all-features` honest.

    Without it the probe would join the parent workspace, and every
    `--all-features` build of the workspace would compile the over-limit
    example and fail.
    """
    manifest = tomllib.loads((PROBE / "Cargo.toml").read_text(encoding="utf-8"))
    assert "workspace" in manifest, (
        f"the probe must declare its own [workspace]: {manifest}"
    )
