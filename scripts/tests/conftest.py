"""Shared pytest configuration for the release-helper script tests.

The Lading integration suite is opt-in because it fetches the pinned revision
through `uvx` and drives real Cargo workspaces. The default `make test` lane
collects it but skips every case, so an offline run stays fast and cannot fail
on a missing tool. `make test-bump-confinement` passes the option and runs it.
"""

from __future__ import annotations

import shutil

import pytest

#: Commands the integration suite cannot run without.
REQUIRED_TOOLS: tuple[str, ...] = ("uvx", "cargo")


def pytest_addoption(parser: pytest.Parser) -> None:
    """Register the opt-in flag for the Lading integration suite."""
    parser.addoption(
        "--run-lading-integration",
        action="store_true",
        default=False,
        help=(
            "Run the bump confinement tests against the pinned Lading "
            "revision (requires uvx, cargo and network access on first use)."
        ),
    )


@pytest.fixture(name="lading_integration")
def lading_integration_fixture(request: pytest.FixtureRequest) -> None:
    """Skip unless the integration flag is set and both tools are on PATH."""
    if not request.config.getoption("--run-lading-integration"):
        pytest.skip(
            "pass --run-lading-integration to run the Lading integration tests"
        )
    missing = [tool for tool in REQUIRED_TOOLS if shutil.which(tool) is None]
    if missing:
        pytest.skip(f"required tools are not on PATH: {', '.join(missing)}")