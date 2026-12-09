"""Behaviour of the Windows-target provisioning helper.

``scripts/whitaker_windows_target.py`` decides which toolchains the Windows
``rust-std`` is added to, and it exists because that decision is easy to get
wrong: an interrupted upgrade leaves the installer's configured channel ahead
of the suite it actually staged, and a channel whose toolchain is absent must
be skipped rather than downloaded. None of that is visible from a successful
real run, because a real run only exercises the state the machine happens to
be in.

The tools below are faked at the module's single process boundary. The fake
answers the four queries the helper makes and records the installs it asks
for, so a test can assert both what was decided and what was written.
"""

from __future__ import annotations

import json
import pathlib
import subprocess
import sys

import pytest

SCRIPT_DIRECTORY = pathlib.Path(__file__).resolve().parents[1]
if str(SCRIPT_DIRECTORY) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIRECTORY))

# The script directory is not a package, so the import follows the path
# insertion above; E402 is expected here and nowhere else.
from whitaker_windows_target import (  # noqa: E402
    ToolchainLookupError,
    check,
    configured_channel,
    default_installer,
    install,
    installer_beside,
    survey,
)

#: The channel the fake installer stages, and the one its dry run names.
STAGED_CHANNEL = "nightly-staged"
CONFIGURED_CHANNEL = "nightly-configured"
#: The host-qualified identities rustup reports for those channels.
STAGED_IDENTITY = f"{STAGED_CHANNEL}-x86_64-unknown-linux-gnu"
CONFIGURED_IDENTITY = f"{CONFIGURED_CHANNEL}-x86_64-unknown-linux-gnu"
TARGET = "x86_64-pc-windows-msvc"


def completed(returncode: int = 0, stdout: str = "", stderr: str = ""):
    """Return a finished-process record shaped like the helper's boundary.

    Parameters
    ----------
    returncode : int
        The exit status the fake reports.
    stdout : str
        Standard output the fake captured.
    stderr : str
        Standard error the fake captured.

    Returns
    -------
    subprocess.CompletedProcess
        The record, with an empty argument list.
    """
    return subprocess.CompletedProcess([], returncode, stdout, stderr)


class FakeTools:
    """Answer the helper's queries from one small, editable world.

    Attributes
    ----------
    staged : list of str
        The channels ``list --json`` reports.
    installed : list of str
        The toolchains ``rustup toolchain list`` reports.
    targets : dict
        Toolchain identity to the triples it already has.
    dry_run_fails : bool
        Whether the installer's dry run exits non-zero, as it does when its
        configured toolchain is not installed.
    installs : list
        Every ``("add", identity, target)`` the helper asked for.
    """

    def __init__(self) -> None:
        """Start a world with one staged channel and one configured channel."""
        self.staged = [STAGED_CHANNEL]
        self.configured = CONFIGURED_CHANNEL
        self.installed = [STAGED_IDENTITY, CONFIGURED_IDENTITY]
        self.targets = {STAGED_IDENTITY: set(), CONFIGURED_IDENTITY: set()}
        self.dry_run_fails = False
        self.installs: list[tuple[str, str, str]] = []

    def __call__(self, argv: list[str], *, deadline: int, check: bool = True):
        """Return the fake answer for one command line.

        Parameters
        ----------
        argv : list of str
            The command the helper asked for.
        deadline : int
            Unused; the helper's own budget is not under test.
        check : bool
            Whether a non-zero exit would be an error, as the real boundary
            treats it. The fake raises only where the real one would.

        Returns
        -------
        subprocess.CompletedProcess
            The recorded answer.
        """
        if argv[1:] == ["install", "--dry-run"]:
            if self.dry_run_fails:
                result = completed(1, stderr="toolchain not installed")
            else:
                result = completed(0, stderr=f"Toolchain: {self.configured}\n")
            return self._checked(result, check)
        if argv[1:] == ["list", "--json"]:
            body = json.dumps({"toolchains": [{"channel": c} for c in self.staged]})
            return completed(0, stdout=body)
        if argv[1:] == ["toolchain", "list"]:
            return completed(0, stdout="\n".join(self.installed) + "\n")
        if argv[1:4] == ["target", "list", "--installed"]:
            identity = argv[5]
            return completed(0, stdout="\n".join(self.targets[identity]))
        if argv[1:3] == ["target", "add"]:
            identity, target = argv[4], argv[5]
            self.installs.append(("add", identity, target))
            self.targets[identity].add(target)
            return completed(0)
        raise AssertionError(f"unexpected command: {argv}")

    @staticmethod
    def _checked(result, check: bool):
        """Raise for a failing result where the real boundary would.

        Parameters
        ----------
        result : subprocess.CompletedProcess
            The fake's answer.
        check : bool
            Whether a failing result is an error.

        Returns
        -------
        subprocess.CompletedProcess
            The same result, when it is not a failure.
        """
        if check and result.returncode != 0:
            raise subprocess.CalledProcessError(result.returncode, [])
        return result


@pytest.fixture()
def tools(monkeypatch: pytest.MonkeyPatch) -> FakeTools:
    """Replace the helper's process boundary with a fake world.

    Parameters
    ----------
    monkeypatch : pytest.MonkeyPatch
        Pytest's scoped attribute patcher.

    Returns
    -------
    FakeTools
        The fake world the test may edit.
    """
    fake = FakeTools()
    monkeypatch.setattr("whitaker_windows_target._run", fake)
    return fake


def test_survey_reports_a_staged_channel_with_no_toolchain(tools: FakeTools) -> None:
    """A staged channel whose toolchain rustup lacks is reported, not fatal.

    The suite cannot run on a compiler that is absent, and `rustup target add`
    would download one. Skipping it keeps the surviving channels provisioned
    instead of failing the whole gate.
    """
    tools.installed = [STAGED_IDENTITY]
    satisfied, missing, absent = survey("installer", TARGET)
    assert absent == [CONFIGURED_CHANNEL], f"the absent channel is {absent}"
    assert missing == [STAGED_IDENTITY], f"the missing identity is {missing}"
    assert satisfied == [], f"nothing should be satisfied: {satisfied}"


def test_survey_covers_the_staged_and_configured_channels(tools: FakeTools) -> None:
    """Both channels are surveyed, because an upgrade can leave them divergent.

    Provisioning only the configured channel would leave the surviving suite
    without the standard library; provisioning only the staged ones would
    leave a first install unprovisioned.
    """
    _, missing, absent = survey("installer", TARGET)
    assert absent == [], "both identities are installed in this world"
    assert set(missing) == {STAGED_IDENTITY, CONFIGURED_IDENTITY}, (
        f"both channels must be surveyed: {missing}"
    )


def test_survey_continues_when_the_dry_run_fails(tools: FakeTools) -> None:
    """An unverifiable configured channel does not abort the survey.

    The installer verifies its configured toolchain before printing anything,
    so a failed dry run is exactly the interrupted-upgrade state the staged
    channels exist to survive.
    """
    tools.dry_run_fails = True
    _, missing, _ = survey("installer", TARGET)
    assert missing == [STAGED_IDENTITY], (
        f"the staged channel must still be surveyed: {missing}"
    )


def test_configured_channel_is_none_when_the_dry_run_fails(tools: FakeTools) -> None:
    """The configured channel is optional, not an error, when it cannot be read."""
    tools.dry_run_fails = True
    assert configured_channel("installer") is None


def test_survey_raises_when_no_candidate_has_a_toolchain(tools: FakeTools) -> None:
    """With nothing installed there is nothing to provision, and that is an error."""
    tools.installed = []
    with pytest.raises(ToolchainLookupError):
        survey("installer", TARGET)


def test_install_adds_only_the_missing_identity(tools: FakeTools) -> None:
    """Provisioning writes once per identity that lacks the target.

    The already-provisioned identity is left alone: a second `rustup target
    add` would be wasted work on every run.
    """
    tools.targets[STAGED_IDENTITY] = {TARGET}
    assert install(installer="installer") == 0, "install must succeed"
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
    assert install(installer="installer") == 0
    assert tools.installs == [], f"nothing should be installed: {tools.installs}"


def test_check_names_the_missing_target_and_toolchain(
    tools: FakeTools, capsys: pytest.CaptureFixture[str]
) -> None:
    """A failed check tells the operator what is missing and how to add it.

    A bare non-zero exit would read as a lint failure; the message is what
    turns it into a prerequisite.
    """
    assert check(installer="installer") == 1, "a missing target must fail the check"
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
    assert check(installer="installer") == 0


def test_a_launch_failure_is_reported_not_raised(tools: FakeTools) -> None:
    """A missing installer yields a message and a status, not a traceback."""

    def refuse(argv: list[str], *, deadline: int, check: bool = True):
        """Refuse every command, as a missing installer does.

        Parameters
        ----------
        argv : list of str
            The command, unused.
        deadline : int
            The budget, unused.
        check : bool
            Whether a failure is an error, unused.

        Raises
        ------
        ToolchainLookupError
            Always.
        """
        raise ToolchainLookupError("could not run installer")

    tools.__call__ = refuse  # type: ignore[method-assign]
    assert check(installer="installer") == 1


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
    assert installer_beside(str(launcher)) == installer
    assert default_installer(str(launcher)) == str(installer)


def test_the_installer_falls_back_to_path(tmp_path: pathlib.Path) -> None:
    """A launcher with no installer beside it uses whatever `PATH` resolves."""
    launcher = tmp_path / "whitaker"
    launcher.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
    launcher.chmod(0o755)
    assert installer_beside(str(launcher)) is None
    assert default_installer(str(launcher)) == "whitaker-installer"