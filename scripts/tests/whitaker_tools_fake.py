"""A fake toolchain world for the Windows-target provisioning helper.

``scripts/whitaker_windows_target.py`` decides which toolchains the Windows
``rust-std`` is added to, and that decision is invisible from a successful
real run: a real run only exercises the state the machine happens to be in.
The fake here answers the four queries the helper makes and records the
installs it asks for, so a test can assert both what was decided and what was
written.

It lives apart from the tests that use it because it is machinery, not a
contract: the tests state the behaviour, and this file states how a world is
described. Nothing here runs a toolchain.
"""

from __future__ import annotations

import json
import subprocess
import typing as typ

from whitaker_channel_model import ToolchainLookupError

#: The channel the fake installer stages, and the one its dry run names.
STAGED_CHANNEL = "nightly-staged"
CONFIGURED_CHANNEL = "nightly-configured"
#: The host-qualified identities rustup reports for those channels.
STAGED_IDENTITY = f"{STAGED_CHANNEL}-x86_64-unknown-linux-gnu"
CONFIGURED_IDENTITY = f"{CONFIGURED_CHANNEL}-x86_64-unknown-linux-gnu"
TARGET = "x86_64-pc-windows-msvc"


def completed(
    returncode: int = 0, stdout: str = "", stderr: str = ""
) -> subprocess.CompletedProcess[str]:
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
    target_query_fails : bool
        Whether ``rustup target list --installed`` exits non-zero.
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
        self.target_query_fails = False
        self.add_target_fails = False
        self.installs: list[tuple[str, str, str]] = []

    def __call__(
        self, argv: list[str], *, deadline: int, check: bool = True
    ) -> subprocess.CompletedProcess[str]:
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
        handler = self._handler_for(argv)
        return self._checked(handler(argv), check)

    def _handler_for(
        self, argv: list[str]
    ) -> typ.Callable[[list[str]], subprocess.CompletedProcess[str]]:
        """Return the answer for the command shape *argv* names.

        Each query is one small method, so a new command is one entry here
        and one method beside it rather than another branch in a ladder.

        Parameters
        ----------
        argv : list of str
            The command the helper asked for.

        Returns
        -------
        callable
            A method taking the same argv and returning its answer.

        Raises
        ------
        AssertionError
            If the command is not one the helper is known to make.
        """
        shapes = {
            ("install", "--dry-run"): self._dry_run,
            ("list", "--json"): self._staged,
            ("toolchain", "list"): self._toolchains,
            ("target", "list", "--installed"): self._installed_targets,
            ("target", "add"): self._add_target,
        }
        key = tuple(argv[1:4]) if argv[1:3] == ["target", "list"] else tuple(argv[1:3])
        for prefix, handler in shapes.items():
            if tuple(argv[1 : 1 + len(prefix)]) == prefix:
                return handler
        raise AssertionError(f"unexpected command: {argv} (key {key})")

    def _dry_run(self, argv: list[str]) -> subprocess.CompletedProcess[str]:
        """Answer the installer's dry run, honouring the failure switch.

        Parameters
        ----------
        argv : list of str
            The command, unused beyond its shape.

        Returns
        -------
        subprocess.CompletedProcess
            The configured channel, or a failure.
        """
        if self.dry_run_fails:
            return completed(1, stderr="toolchain not installed")
        return completed(0, stderr=f"Toolchain: {self.configured}\n")

    def _staged(self, argv: list[str]) -> subprocess.CompletedProcess[str]:
        """Answer the installer's staged-suite listing.

        Parameters
        ----------
        argv : list of str
            The command, unused beyond its shape.

        Returns
        -------
        subprocess.CompletedProcess
            The staged channels as JSON.
        """
        body = json.dumps({"toolchains": [{"channel": c} for c in self.staged]})
        return completed(0, stdout=body)

    def _toolchains(self, argv: list[str]) -> subprocess.CompletedProcess[str]:
        """Answer the installed-toolchain listing.

        Parameters
        ----------
        argv : list of str
            The command, unused beyond its shape.

        Returns
        -------
        subprocess.CompletedProcess
            One installed toolchain per line, as rustup reports them.
        """
        return completed(0, stdout="\n".join(self.installed) + "\n")

    def _installed_targets(self, argv: list[str]) -> subprocess.CompletedProcess[str]:
        """Answer the target listing for one toolchain.

        A world with ``target_query_fails`` reports the query failure the
        helper's real boundary would turn into a lookup error.

        Parameters
        ----------
        argv : list of str
            The command, whose last word is the toolchain identity.

        Returns
        -------
        subprocess.CompletedProcess
            The triples that identity has, or a failure.
        """
        if self.target_query_fails:
            return completed(1, stderr="error: target query failed")
        return completed(0, stdout="\n".join(self.targets[argv[5]]))

    def _add_target(self, argv: list[str]) -> subprocess.CompletedProcess[str]:
        """Record one target install and apply it to the fake world.

        A world with ``add_target_fails`` answers the install non-zero, as a
        `rustup target add` does when its toolchain cannot be reached.

        Parameters
        ----------
        argv : list of str
            The command, whose last two words are the identity and target.

        Returns
        -------
        subprocess.CompletedProcess
            A successful install, or a failure when the world says so.
        """
        identity, target = argv[4], argv[5]
        self.installs.append(("add", identity, target))
        if self.add_target_fails:
            return completed(1)
        self.targets[identity].add(target)
        return completed(0)

    @staticmethod
    def _checked(
        result: subprocess.CompletedProcess[str], check: bool
    ) -> subprocess.CompletedProcess[str]:
        """Raise for a failing result as the helper's `_run` would.

        `_run` converts a `CalledProcessError` it raises from
        `subprocess.run(check=True)` into `ToolchainLookupError`. The fake
        raises the same type, so a test that drives the helper through this
        callable exercises the helper's real error handling rather than a
        `CalledProcessError` the real boundary would never let escape.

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

        Raises
        ------
        ToolchainLookupError
            When the answer is a failure and *check* is set.
        """
        if check and result.returncode != 0:
            detail = result.stderr.strip() or "called process"
            raise ToolchainLookupError(f"{result.returncode} failed: {detail}")
        return result
