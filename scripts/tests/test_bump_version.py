"""Tests for the Lading-backed workspace version wrapper."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from scripts import bump_version

Command = list[str]
RunRecorder = list[Command]


def _install_run(monkeypatch: pytest.MonkeyPatch, status: int = 0) -> RunRecorder:
    """Replace `subprocess.run` with a recorder returning *status*."""
    commands: RunRecorder = []

    def fake_run(
        command: Command, *, check: bool
    ) -> subprocess.CompletedProcess[bytes]:
        """Record the command and return the requested status."""
        commands.append(list(command))
        assert check is False, "the wrapper must let Lading report its own failure"
        return subprocess.CompletedProcess(command, status)

    monkeypatch.setattr(bump_version.subprocess, "run", fake_run)
    return commands


@pytest.mark.parametrize("dry_run", [False, True], ids=["live", "dry-run"])
def test_command_shape(dry_run: bool) -> None:
    """Build the pinned `uvx` command and append `--dry-run` only when asked."""
    command = bump_version.build_lading_command(
        "1.2.3", Path("workspace"), dry_run=dry_run
    )
    expected = [
        "uvx",
        "--python",
        bump_version.LADING_PYTHON,
        "--from",
        bump_version.LADING_SOURCE,
        "lading",
        "bump",
        "1.2.3",
        "--workspace-root",
        "workspace",
    ]
    if dry_run:
        expected.append("--dry-run")
    assert command == expected


@pytest.mark.parametrize(
    "argv",
    [
        pytest.param(["bump_version.py"], id="missing-version"),
        pytest.param(["bump_version.py", "1.2.3", "--force"], id="unknown-flag"),
        pytest.param(["bump_version.py", "--dry-run"], id="flag-as-version"),
        pytest.param(["bump_version.py", "-1.2.3"], id="leading-dash-version"),
        pytest.param(
            ["bump_version.py", "1.2.3", "--dry-run", "extra"],
            id="extra-argument",
        ),
    ],
)
def test_invalid_arguments_print_usage_and_skip_the_subprocess(
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    argv: list[str],
) -> None:
    """Reject a malformed command line without invoking `uvx`."""

    def fail_run(*_args: object, **_kwargs: object) -> None:
        """Fail the test if the wrapper starts a subprocess."""
        pytest.fail("subprocess.run must not be called for invalid arguments")

    monkeypatch.setattr(bump_version.subprocess, "run", fail_run)
    exit_status = bump_version.main(argv)
    captured = capsys.readouterr()
    assert exit_status == 1, "invalid arguments must fail"
    assert "Usage:" in captured.err, "invalid arguments must print the usage message"
    assert captured.out == "", "the usage message belongs on stderr"


@pytest.mark.parametrize("status", [0, 1, 2])
def test_child_status_is_propagated(
    monkeypatch: pytest.MonkeyPatch, status: int
) -> None:
    """Return the Lading exit status unchanged."""
    commands = _install_run(monkeypatch, status)
    assert bump_version.main(["bump_version.py", "1.2.3"]) == status
    assert len(commands) == 1, "one bump must run exactly one child command"


def test_dry_run_reaches_the_child(monkeypatch: pytest.MonkeyPatch) -> None:
    """Pass `--dry-run` through to the child when requested."""
    commands = _install_run(monkeypatch)
    assert bump_version.main(["bump_version.py", "1.2.3", "--dry-run"]) == 0
    assert commands[0][-1] == "--dry-run"


@pytest.mark.parametrize(
    "version",
    [
        "0.0.0",
        "1.2.3",
        "1.2.3-rc.1",
        "1.2.3+build.5",
        "1.2.3-rc.1+build.5",
    ],
)
def test_valid_semver_reaches_the_child(
    monkeypatch: pytest.MonkeyPatch, version: str
) -> None:
    """Accept every well-formed SemVer form, including suffixes."""
    commands = _install_run(monkeypatch)
    assert bump_version.main(["bump_version.py", version]) == 0
    assert commands[0][7] == version, "the child must receive the requested version"


@pytest.mark.parametrize(
    "version",
    [
        "01.2.3",
        "1.02.3",
        "1.2",
        "1.2.3.4",
        "v1.2.3",
        "1.2.3-",
        "1.2.3+",
        "1.2.3_beta",
        "1.2.3-01",
        "1.2.3-\u0661a",
    ],
)
def test_invalid_semver_is_rejected_without_a_subprocess(
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
    version: str,
) -> None:
    """Reject a version Lading would write before any child is started."""

    def fail_run(*_args: object, **_kwargs: object) -> None:
        """Fail the test if the wrapper starts a subprocess."""
        pytest.fail("subprocess.run must not be called for an invalid version")

    monkeypatch.setattr(bump_version.subprocess, "run", fail_run)
    assert bump_version.main(["bump_version.py", version]) == 1
    captured = capsys.readouterr()
    assert "semantic version" in captured.err
    assert captured.out == ""


def test_workspace_root_is_the_script_directory_parent(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    """Derive the workspace root from the helper's own location."""
    script = tmp_path / "repository" / "scripts" / "bump_version.py"
    script.parent.mkdir(parents=True)
    script.write_text("", encoding="utf-8")
    monkeypatch.setattr(bump_version, "__file__", str(script))

    result = bump_version._validate_args_and_setup(["bump_version.py", "1.2.3"])

    assert result is not None, "valid arguments must produce a setup result"
    version, root, dry_run = result
    assert version == "1.2.3"
    assert root == script.parent.parent.resolve()
    assert dry_run is False


def test_missing_uvx_reports_the_install_hint(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    """Map an absent `uvx` to status 1 and an actionable diagnostic."""

    def missing_uvx(
        _command: Command, *, check: bool
    ) -> subprocess.CompletedProcess[bytes]:
        """Fail the way a missing `uvx` executable does."""
        assert check is False, "the wrapper must not ask subprocess to raise"
        raise FileNotFoundError("uvx")

    monkeypatch.setattr(bump_version.subprocess, "run", missing_uvx)
    assert bump_version.main(["bump_version.py", "1.2.3"]) == 1
    captured = capsys.readouterr()
    assert captured.err.strip() == (
        "Error: uvx not found; install uv to run the release helper"
    )