"""The probe crate's host-target compile contract.

`make check-windows-complexity-gate` is the probe driver: it builds the
fixture for `x86_64-pc-windows-msvc` with Whitaker's lint, requires the
in-limit example to pass and the over-limit example to be reported above the
threshold, and cannot run without the target's `rust-std`.

This module is the portable half. On a non-Windows host the crate roots every
item on `#[cfg(windows)]`, so both the default and `over_limit` builds compile
an empty crate and must succeed; the host platform decides whether the `cfg`
applies, regardless of whether the cross-target toolchain is installed. The
tests assert that the manifest is valid, the crate stays outside the parent
workspace, and the `over_limit` feature is declared and builds on the host.
They do not exercise the excluded Windows-only modules or make the over-limit
binding fail: that failure is the Windows-target lint's, driven by the Make
target above.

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
    """The default host build compiles, with the `cfg(windows)` items excluded.

    The crate roots every item on `cfg(windows)`, so a host build compiles the
    empty crate and must succeed. This checks the manifest and the crate's
    syntax survive on a non-Windows host; the in-limit lint result itself is
    checked only by `make check-windows-complexity-gate` at the Windows
    target.
    """
    completed = _cargo(cargo, "check", "--quiet", "--offline")
    assert completed.returncode == 0, (
        f"the probe did not compile: {completed.stderr}{completed.stdout}"
    )


def test_the_over_limit_feature_is_a_distinct_compilation(cargo: str) -> None:
    """The manifest declares `over_limit`, and the host feature build succeeds.

    The gate relies on `--features over_limit` selecting a second compilation
    to report. This test checks the manifest declaration and that the host
    build with that feature succeeds; it does not check which module the
    feature selects, because the host build excludes the `cfg(windows)` items.
    """
    manifest = (PROBE / "Cargo.toml").read_text(encoding="utf-8")
    assert "over_limit = []" in manifest, manifest
    enabled = _cargo(
        cargo, "check", "--quiet", "--offline", "--features", "over_limit"
    )
    # The host build excludes the `cfg(windows)` items, so it succeeds; the
    # over-limit failure is the Windows-target lint's, which the verifier
    # drives through `make check-windows-complexity-gate`.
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
