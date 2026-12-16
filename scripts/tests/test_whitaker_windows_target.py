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
from whitaker_windows_target import (  # noqa: E402
    ToolchainLookupError,
    check,
    configured_channel,
    default_installer,
    install,
    installer_beside,
    survey,
)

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


class _RefusingTools(FakeTools):
    """A world whose every command fails to launch.

    Subclassing the fake and overriding the call keeps the seam the helper
    already uses: the module binds whatever callable it is given, so a test
    supplies a callable rather than rewriting the module attribute.
    """

    def __call__(
        self, argv: list[str], *, deadline: int, check: bool = True
    ) -> typ.Never:
        """Raise the lookup error a missing installer produces."""
        raise ToolchainLookupError("could not run installer")


def test_a_launch_failure_is_reported_not_raised(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    """A missing installer yields a message and a status, not a traceback."""
    monkeypatch.setattr("whitaker_windows_target._run", _RefusingTools())
    assert check(installer="installer") == 1, "a launch failure must fail the check"
    printed = capsys.readouterr().out
    assert "could not run installer" in printed, printed


def test_install_reports_a_failed_add_and_stops(
    tools: FakeTools, capsys: pytest.CaptureFixture[str]
) -> None:
    """A failed `rustup target add` is reported, and the run stops non-zero.

    The helper must not print "installed" for a target that was not, nor keep
    going to the next toolchain as though nothing happened. The fake answers
    the add non-zero through `_checked`, which raises where the real boundary
    would.
    """
    tools.targets[STAGED_IDENTITY] = {TARGET}
    tools.add_target_fails = True
    assert install(installer="installer") == 1, "a failed add must fail the run"
    printed = capsys.readouterr().out
    assert CONFIGURED_IDENTITY in printed, printed
    assert "installed for" not in printed or "is installed" not in printed, (
        f"a failed install must not claim success: {printed}"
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
    assert installer_beside(str(launcher)) == installer
    assert default_installer(str(launcher)) == str(installer)


def test_the_installer_falls_back_to_path(tmp_path: pathlib.Path) -> None:
    """A launcher with no installer beside it uses whatever `PATH` resolves."""
    launcher = tmp_path / "whitaker"
    launcher.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
    launcher.chmod(0o755)
    assert installer_beside(str(launcher)) is None
    assert default_installer(str(launcher)) == "whitaker-installer"