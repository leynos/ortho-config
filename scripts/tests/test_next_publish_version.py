"""Tests for choosing the next unpublished version for the publish dry run."""

from __future__ import annotations

import typing as typ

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
            "0.12.0", {"a": ["0.13.0-rc.1", "0.12.0"]}, "0.12.1", id="prerelease-ignored"
        ),
        pytest.param("0.12.0", {}, "0.12.1", id="nothing-published"),
    ],
)
def test_next_version_is_above_everything_published(
    workspace: str, published: dict[str, list[str]], expected: str
) -> None:
    """The result is the next patch above the workspace and the registry."""
    assert (
        chooser.next_unpublished(workspace, ["a", "b"], _index(published)) == expected
    )


def test_a_workspace_version_that_is_not_plain_is_refused() -> None:
    """A prerelease workspace version has no next patch to choose."""
    with pytest.raises(ValueError, match="not X.Y.Z"):
        chooser.next_unpublished("0.12.0-rc.1", ["a"], _index({}))


def test_packages_selects_every_crate_in_the_publish_order(
    tmp_path: pathlib.Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """`--packages` names the whole plan, so no crate skips verification."""
    (tmp_path / "Cargo.toml").write_text(
        '[workspace.package]\nversion = "0.1.0"\n', encoding="utf-8"
    )
    (tmp_path / "lading.toml").write_text(
        '[publish]\norder = ["leaf", "dependent"]\n', encoding="utf-8"
    )
    assert chooser.main(["--workspace-root", str(tmp_path), "--packages"]) == 0
    assert capsys.readouterr().out == "-p leaf -p dependent\n"
