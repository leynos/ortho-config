"""Behaviour of the Windows-target provisioning helper.

``scripts/whitaker_windows_target.py`` decides which toolchains the Windows
``rust-std`` is added to, and it exists because that decision is easy to get
wrong: an interrupted upgrade leaves the installer's configured channel ahead
of the suite it actually staged, and a channel whose toolchain is absent must
be skipped rather than downloaded. None of that is visible from a successful
real run, because a real run only exercises the state the machine happens to
be in.

The toolchain world is faked at the helper's process boundary and injected
through the ``runner`` and ``which`` parameters. The real process boundary
has its own tests, which run small Python children so a launch failure, a
non-zero exit and a deadline are all observed rather than assumed.
"""

from __future__ import annotations

import os
import pathlib
import shutil
import subprocess
import sys
import time
import typing as typ

import pytest

SCRIPT_DIRECTORY = pathlib.Path(__file__).resolve().parents[1]
if str(SCRIPT_DIRECTORY) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIRECTORY))

# The script directory is not a package, so the import follows the path
# insertion above; E402 is expected here and nowhere else.
from whitaker_tools_fake import (  # noqa: E402
    CONFIGURED_CHANNEL,
    CONFIGURED_IDENTITY,
    STAGED_CHANNEL,
    STAGED_IDENTITY,
    TARGET,
    FakeTools,
)
from whitaker_channel_model import ToolchainLookupError, ToolchainRequest  # noqa: E402
from whitaker_installer import (  # noqa: E402
    PathLookup,
    default_installer,
    installer_beside,
    is_executable as host_executable,
    launcher_program,
)
from whitaker_survey import survey  # noqa: E402
from whitaker_toolchain import configured_channel, run_command  # noqa: E402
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
    """Return the command seams with *runner* and unused lookup seams.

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
    """Return a request naming an explicit installer.

    Returns
    -------
    ToolchainRequest
        The request the provisioning command should run.
    """
    return ToolchainRequest(installer="installer")


@pytest.fixture()
def tools() -> FakeTools:
    """Return a fake toolchain world the test may edit.

    Returns
    -------
    FakeTools
        The fake world the test injects as the process runner.
    """
    return FakeTools()


def test_survey_reports_a_staged_channel_with_no_toolchain(tools: FakeTools) -> None:
    """A staged channel whose toolchain rustup lacks is reported, not fatal.

    The suite cannot run on a compiler that is absent, and `rustup target add`
    would download one. Skipping it keeps the surviving channels provisioned
    instead of failing the whole gate.
    """
    tools.installed = [STAGED_IDENTITY]
    result = survey("installer", TARGET, runner=tools)
    assert result.absent == (CONFIGURED_CHANNEL,), (
        f"the absent channel is {result.absent}"
    )
    assert result.missing == (STAGED_IDENTITY,), (
        f"the missing identity is {result.missing}"
    )
    assert result.satisfied == (), f"nothing should be satisfied: {result.satisfied}"


def test_survey_covers_the_staged_and_configured_channels(tools: FakeTools) -> None:
    """Both channels are surveyed, because an upgrade can leave them divergent.

    Provisioning only the configured channel would leave the surviving suite
    without the standard library; provisioning only the staged ones would
    leave a first install unprovisioned.
    """
    result = survey("installer", TARGET, runner=tools)
    assert result.absent == (), "both identities are installed in this world"
    assert set(result.missing) == {STAGED_IDENTITY, CONFIGURED_IDENTITY}, (
        f"both channels must be surveyed: {result.missing}"
    )


def test_survey_continues_when_the_dry_run_fails(tools: FakeTools) -> None:
    """An unverifiable configured channel does not abort the survey.

    The installer verifies its configured toolchain before printing anything,
    so a failed dry run is exactly the interrupted-upgrade state the staged
    channels exist to survive. The reason it failed stays visible on the
    result rather than being collapsed into an absent channel.
    """
    tools.dry_run_fails = True
    result = survey("installer", TARGET, runner=tools)
    assert result.missing == (STAGED_IDENTITY,), (
        f"the staged channel must still be surveyed: {result.missing}"
    )
    assert result.configured.channel is None, (
        f"a failed dry run named {result.configured.channel!r}"
    )
    assert result.configured.reason is not None, (
        "a failed dry run must carry its reason"
    )


def test_configured_channel_reports_the_failure_reason(tools: FakeTools) -> None:
    """The configured channel result explains a failed dry run to its caller."""
    tools.dry_run_fails = True
    result = configured_channel("installer", runner=tools)
    assert result.channel is None, "a failed dry run names no channel"
    assert result.reason == "the installer dry run exited 1: toolchain not installed", (
        f"the failure reason must be reported: {result.reason}"
    )


def test_configured_channel_reads_a_successful_dry_run() -> None:
    """A successful dry run yields the channel with no failure reason."""
    result = configured_channel("installer", runner=FakeTools())
    assert result.channel == CONFIGURED_CHANNEL, (
        f"the configured channel is {result.channel}"
    )
    assert result.reason is None, f"no reason is expected: {result.reason}"


def test_survey_raises_when_no_candidate_has_a_toolchain(tools: FakeTools) -> None:
    """With nothing installed there is nothing to provision, and that is an error."""
    tools.installed = []
    with pytest.raises(ToolchainLookupError):
        survey("installer", TARGET, runner=tools)


def test_install_adds_only_the_missing_identity(tools: FakeTools) -> None:
    """Provisioning writes once per identity that lacks the target.

    The already-provisioned identity is left alone: a second `rustup target
    add` would be wasted work on every run.
    """
    tools.targets[STAGED_IDENTITY] = {TARGET}
    status = install(_request(), _seams(tools))
    assert status == 0, "install must succeed"
    assert tools.installs == [("add", CONFIGURED_IDENTITY, TARGET)], (
        f"unexpected installs: {tools.installs}"
    )


def test_install_is_idempotent_when_both_identities_have_the_target(
    tools: FakeTools,
) -> None:
    """A second run writes nothing, so a warm gate stays warm."""
    tools.targets = {
        STAGED_IDENTITY: {TARGET},
        CONFIGURED_IDENTITY: {TARGET},
    }
    status = install(_request(), _seams(tools))
    assert status == 0, "install must succeed when both identities have the target"
    assert tools.installs == [], f"nothing should be installed: {tools.installs}"


def test_check_names_the_missing_target_and_toolchain(
    tools: FakeTools, capsys: pytest.CaptureFixture[str]
) -> None:
    """A failed check tells the operator what is missing and how to add it.

    A bare non-zero exit would read as a lint failure; the message is what
    turns it into a prerequisite.
    """
    status = check(_request(), _seams(tools))
    assert status == 1, "a missing target must fail the check"
    printed = capsys.readouterr().out
    assert TARGET in printed and CONFIGURED_IDENTITY in printed, printed
    assert "make install-whitaker-windows-target" in printed, printed


def test_check_succeeds_when_every_identity_has_the_target(
    tools: FakeTools,
) -> None:
    """A provisioned world passes, so the gate can proceed."""
    tools.targets = {
        STAGED_IDENTITY: {TARGET},
        CONFIGURED_IDENTITY: {TARGET},
    }
    status = check(_request(), _seams(tools))
    assert status == 0, "a provisioned world must pass the check"


class _RefusingTools(FakeTools):
    """A world whose every command fails to launch."""

    def __call__(
        self, argv: list[str], *, deadline: int, check: bool = True
    ) -> typ.Never:
        """Raise the lookup error a missing installer produces."""
        raise ToolchainLookupError("could not run installer")


def test_a_launch_failure_is_reported_not_raised(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A missing installer yields a message and a status, not a traceback."""
    status = check(_request(), _seams(_RefusingTools()))
    assert status == 1, "a launch failure must fail the check"
    printed = capsys.readouterr().out
    assert "could not run installer" in printed, printed


def test_install_reports_a_failed_add_and_stops(
    tools: FakeTools, capsys: pytest.CaptureFixture[str]
) -> None:
    """A failed `rustup target add` is reported, and the run stops non-zero.

    The helper must not print a success line for a target that was not
    installed, nor keep going to the next toolchain as though nothing
    happened. The fake answers the add non-zero through `_checked`, which
    raises where the real boundary would.
    """
    tools.targets[STAGED_IDENTITY] = {TARGET}
    tools.add_target_fails = True
    status = install(_request(), _seams(tools))
    assert status == 1, "a failed add must fail the run"
    printed = capsys.readouterr().out
    assert f"not installed for {CONFIGURED_IDENTITY}" in printed, printed
    success_line = f"whitaker windows target: {TARGET} installed for {CONFIGURED_IDENTITY}"
    assert success_line not in printed, (
        f"a failed install must not claim success: {printed}"
    )
    installed_line = f"whitaker windows target: {TARGET} is installed for"
    assert installed_line not in printed, (
        f"a failed install must not claim the target is installed: {printed}"
    )


def test_the_installer_is_the_one_beside_the_launcher(tmp_path: pathlib.Path) -> None:
    """A launcher in a private directory selects that directory's installer.

    The wrapper resolves `whitaker-installer` beside itself first, so the
    helper must search the same way; naming the `PATH` installer would survey
    a different installation from the one the gate lints with.
    """
    launcher = tmp_path / "whitaker"
    installer = tmp_path / "whitaker-installer"
    for path in (launcher, installer):
        path.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        path.chmod(0o755)
    assert installer_beside(
        str(launcher), which=shutil.which, platform=os.name, is_executable=host_executable
    ) == installer, "the installer beside the launcher must be selected"
    assert default_installer(
        str(launcher), which=shutil.which, platform=os.name, is_executable=host_executable
    ) == str(installer), "the default installer must be the one beside the launcher"


def test_the_installer_falls_back_to_path(tmp_path: pathlib.Path) -> None:
    """A launcher with no installer beside it uses whatever `PATH` resolves."""
    launcher = tmp_path / "whitaker"
    launcher.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
    launcher.chmod(0o755)
    assert installer_beside(
        str(launcher), which=shutil.which, platform=os.name, is_executable=host_executable
    ) is None, "no installer is staged beside this launcher"
    assert default_installer(
        str(launcher), which=shutil.which, platform=os.name, is_executable=host_executable
    ) == "whitaker-installer", "without a sibling installer the PATH name must be used"


def _lookup_only(*names: str) -> PathLookup:
    """Return a ``which`` double that resolves only *names*.

    Parameters
    ----------
    *names : str
        The command words the lookup resolves to themselves.

    Returns
    -------
    callable
        A lookup returning the word when it is in *names*, else ``None``.
    """
    return lambda word: word if word in names else None


def test_launcher_program_uses_a_later_resolving_word() -> None:
    """`env <path>` resolves the path, not the `env` wrapper.

    The launcher may carry arguments, and only the wrapped executable has an
    installer staged beside it.
    """
    which = _lookup_only("env", "/opt/suite/bin/whitaker")
    program = launcher_program(
        "env /opt/suite/bin/whitaker", which=which, platform="posix"
    )
    assert program == pathlib.Path("/opt/suite/bin/whitaker"), program


def test_missing_executable_is_a_lookup_error() -> None:
    """The real process boundary turns a launch failure into a lookup error."""
    with pytest.raises(ToolchainLookupError, match="failed"):
        run_command(["/nonexistent/whitaker-for-testing"], deadline=5)


def test_non_zero_exit_honours_the_check_flag() -> None:
    """`check=True` raises; `check=False` returns the failing process.

    Both directions are asserted, because returning the process is what the
    dry-run query relies on to report why it failed.
    """
    argv = [sys.executable, "-c", "import sys; sys.exit(3)"]
    with pytest.raises(ToolchainLookupError, match="failed"):
        run_command(argv, deadline=30, check=True)
    completed = run_command(argv, deadline=30, check=False)
    assert completed.returncode == 3, f"the exit status is {completed.returncode}"


def test_a_command_past_its_deadline_is_a_lookup_error() -> None:
    """A hung command fails at the deadline, and the test itself stays bounded."""
    argv = [sys.executable, "-c", "import time; time.sleep(30)"]
    started = time.monotonic()
    with pytest.raises(ToolchainLookupError, match="failed"):
        run_command(argv, deadline=1)
    elapsed = time.monotonic() - started
    assert elapsed < 15, f"the deadline did not bound the command: {elapsed:.1f}s"
