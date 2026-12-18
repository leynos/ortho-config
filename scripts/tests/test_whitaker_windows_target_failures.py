"""Failure paths of the Windows-target provisioning helper.

The happy-path tests prove which toolchains are provisioned. These prove how a
failure propagates: a failed add stops before a later identity is attempted,
and a failed target query is reported to the operator rather than treated as
an empty target set.

Run via ``make test``, which collects ``scripts/tests`` through
``PYTEST_FLAGS``.
"""

from __future__ import annotations

import pathlib
import sys
import typing as typ

import pytest

SCRIPT_DIRECTORY = pathlib.Path(__file__).resolve().parents[1]
if str(SCRIPT_DIRECTORY) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIRECTORY))

# The script directory is not a package, so the import follows the path
# insertion above; E402 is expected here and nowhere else.
from whitaker_tools_fake import (  # noqa: E402
    CONFIGURED_IDENTITY,
    STAGED_IDENTITY,
    TARGET,
    FakeTools,
)
from whitaker_channel_model import ToolchainLookupError, ToolchainRequest  # noqa: E402
from whitaker_survey import survey  # noqa: E402
from whitaker_windows_target import Seams, check, install  # noqa: E402


def _no_lookup(word: str) -> str | None:
    """Report no command as resolvable; an explicit installer makes it unused.

    Parameters
    ----------
    word : str
        The command word, unused.

    Returns
    -------
    None
        Always, so the lookup resolves nothing.
    """
    return None


def _seams(runner: typ.Callable[..., object]) -> Seams:
    """Return the command seams with *runner* and the unused PATH lookup.

    Parameters
    ----------
    runner : callable
        The process runner to inject.

    Returns
    -------
    Seams
        The seams for a test that names its installer explicitly.
    """
    return Seams(
        runner=runner,
        which=_no_lookup,
        platform="posix",
        is_executable=lambda path: False,
    )


def _request() -> ToolchainRequest:
    """Return a request naming an explicit installer."""
    return ToolchainRequest(installer="installer")


@pytest.fixture()
def tools() -> FakeTools:
    """Return a fake toolchain world with both identities missing the target.

    Returns
    -------
    FakeTools
        The fake world the test injects as the process runner.
    """
    return FakeTools()


def test_a_failed_add_stops_before_a_later_identity(
    tools: FakeTools, capsys: pytest.CaptureFixture[str]
) -> None:
    """One failed add must prevent a second identity from being attempted.

    Both identities lack the target. The first add fails, so the run must
    stop there: an implementation that continued would record a second
    install and could report success for an identity never reached.
    """
    assert len(tools.installed) == 2, "the world must have two identities"
    tools.add_target_fails = True
    status = install(_request(), _seams(tools))
    assert status == 1, "a failed add must fail the run"
    assert tools.installs == [("add", CONFIGURED_IDENTITY, TARGET)], (
        f"only the first identity may be attempted: {tools.installs}"
    )
    printed = capsys.readouterr().out
    assert f"{TARGET} not installed for {CONFIGURED_IDENTITY}" in printed, printed
    assert f"{TARGET} installed for {STAGED_IDENTITY}" not in printed, (
        f"a later identity must not be reported installed: {printed}"
    )


def test_a_failed_target_query_is_reported(tools: FakeTools) -> None:
    """A failed `rustup target list` raises rather than yielding no targets."""
    tools.target_query_fails = True
    with pytest.raises(ToolchainLookupError, match="target query failed"):
        survey("installer", TARGET, runner=tools)


def test_a_failed_target_query_reaches_the_operator(
    tools: FakeTools, capsys: pytest.CaptureFixture[str]
) -> None:
    """The CLI reports a failed target query with a non-zero status."""
    tools.target_query_fails = True
    status = check(_request(), _seams(tools))
    assert status == 1, "a failed target query must fail the check"
    printed = capsys.readouterr().out
    assert "target query failed" in printed, printed
    assert STAGED_IDENTITY not in printed, (
        f"a failed query must not be reported as an identity result: {printed}"
    )


def test_no_candidate_error_preserves_the_dry_run_reason(
    tools: FakeTools, capsys: pytest.CaptureFixture[str]
) -> None:
    """With nothing installed, the CLI reports the dry-run failure as well.

    The no-candidate error must not hide why the configured channel was
    unreadable: an operator needs both facts to repair the installation.
    """
    tools.installed = []
    tools.dry_run_fails = True
    status = check(_request(), _seams(tools))
    assert status == 1, "no installed candidate must fail the check"
    printed = capsys.readouterr().out
    assert "no candidate Whitaker toolchain is installed" in printed, printed
    assert (
        "configured channel unavailable: "
        "the installer dry run exited 1: toolchain not installed"
    ) in printed, printed


def test_a_failed_dry_run_keeps_the_staged_channel_working(
    tools: FakeTools, capsys: pytest.CaptureFixture[str]
) -> None:
    """A staged toolchain still passes when the configured dry run fails."""
    tools.installed = [STAGED_IDENTITY]
    tools.targets[STAGED_IDENTITY] = {TARGET}
    tools.dry_run_fails = True
    status = check(_request(), _seams(tools))
    assert status == 0, "the staged toolchain must remain usable"
    printed = capsys.readouterr().out
    assert "configured channel unavailable:" in printed, printed
    assert f"{TARGET} is installed for {STAGED_IDENTITY}" in printed, printed
