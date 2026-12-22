"""Tests for choosing the next unpublished version for the publish dry run."""

from __future__ import annotations

import email.message
import io
import typing as typ
import urllib.error

import pytest

from scripts import next_publish_version as chooser

if typ.TYPE_CHECKING:
    import pathlib


def _index(published: dict[str, list[str]]) -> chooser.Fetcher:
    """Return a fetcher backed by *published*; unknown crates have none."""
    return lambda crate: published.get(crate, [])


@pytest.mark.parametrize(
    ("workspace", "published", "expected"),
    [
        pytest.param("0.12.0", {"a": ["0.12.0"]}, "0.12.1", id="released-version"),
        pytest.param("0.13.0", {"a": ["0.12.0"]}, "0.13.1", id="workspace-ahead"),
        pytest.param(
            "0.12.0",
            {"a": ["0.12.0"], "b": ["0.12.0", "0.12.3"]},
            "0.12.4",
            id="highest-across-crates",
        ),
        pytest.param(
            "0.12.0",
            {"a": ["0.13.0-rc.1", "0.12.0"]},
            "0.12.1",
            id="prerelease-ignored",
        ),
        pytest.param("0.12.0", {}, "0.12.1", id="nothing-published"),
    ],
)
def test_next_version_is_above_everything_published(
    workspace: str, published: dict[str, list[str]], expected: str
) -> None:
    """The result is the next patch above the workspace and the registry."""
    chosen = chooser.next_unpublished(workspace, ["a", "b"], _index(published))
    assert chosen == expected, f"expected version {expected}, chose {chosen}"


def test_a_workspace_version_that_is_not_plain_is_refused() -> None:
    """A prerelease workspace version has no next patch to choose."""
    with pytest.raises(ValueError, match="not X.Y.Z"):
        chooser.next_unpublished("0.12.0-rc.1", ["a"], _index({}))


def _write_plan(root: pathlib.Path) -> None:
    """Write a two-crate workspace at version 0.1.0 under *root*."""
    (root / "Cargo.toml").write_text(
        '[workspace.package]\nversion = "0.1.0"\n', encoding="utf-8"
    )
    (root / "lading.toml").write_text(
        '[publish]\norder = ["leaf", "dependent"]\n', encoding="utf-8"
    )


def test_packages_selects_every_crate_in_the_publish_order(
    tmp_path: pathlib.Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """`--packages` names the whole plan, so no crate skips verification."""
    _write_plan(tmp_path)
    status = chooser.main(["--workspace-root", str(tmp_path), "--packages"])
    assert status == 0, f"expected success, got status {status}"
    printed = capsys.readouterr().out
    assert printed == "-p leaf -p dependent\n", f"expected both crates: {printed!r}"


def test_the_default_root_is_the_working_directory(
    tmp_path: pathlib.Path,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """With no flags, the plan under the working directory chooses a version.

    Only the network is faked, so `main` reads the index through its own
    `fetch_published` path.
    """
    _write_plan(tmp_path)
    monkeypatch.chdir(tmp_path)
    requested: list[str] = []

    def _open(request: typ.Any, **_: object) -> io.BytesIO:
        """Serve one published version for `dependent` and none for `leaf`."""
        requested.append(request.full_url.rsplit("/", 1)[-1])
        if requested[-1] == "leaf":
            return _failing_opener(404)(request)
        return io.BytesIO(b'{"vers": "0.1.4"}\n')

    status = chooser.main([], opener=_open)
    assert requested == ["leaf", "dependent"], f"expected both crates: {requested}"
    assert status == 0, f"expected success, got status {status}"
    printed = capsys.readouterr().out
    assert printed == "0.1.5\n", f"expected version 0.1.5, printed {printed!r}"


def _failing_opener(code: int) -> chooser.Opener:
    """Return an opener that answers every request with HTTP status *code*."""

    def _open(request: typ.Any, **_: object) -> typ.NoReturn:
        """Refuse *request* with the chosen status."""
        raise urllib.error.HTTPError(
            request.full_url, code, "error", email.message.Message(), None
        )

    return _open


def test_the_index_lines_become_versions() -> None:
    """Each index line is one version; blank lines are skipped."""
    requested: list[str] = []

    def _open(request: typ.Any, **_: object) -> io.BytesIO:
        """Record the URL and serve two versions around a blank line."""
        requested.append(request.full_url)
        return io.BytesIO(b'{"vers": "0.1.0"}\n\n{"vers": "0.2.0"}\n')

    versions = chooser.fetch_published("ortho_config", opener=_open)
    assert versions == ["0.1.0", "0.2.0"], f"expected both versions: {versions}"
    expected = ["https://index.crates.io/or/th/ortho_config"]
    assert requested == expected, f"expected one index request: {requested}"


def test_a_crate_the_index_does_not_hold_has_no_versions() -> None:
    """A 404 is an unpublished crate, not a failure."""
    versions = chooser.fetch_published("absent", opener=_failing_opener(404))
    assert versions == [], f"expected no versions, got {versions}"


def test_any_other_index_error_is_raised() -> None:
    """A registry fault must stop the dry run, not read as unpublished."""
    with pytest.raises(urllib.error.HTTPError) as raised:
        chooser.fetch_published("a", opener=_failing_opener(503))
    assert raised.value.code == 503, f"expected the 503, got {raised.value.code}"
