"""Supporting fixtures for the delegated-bump confinement tests.

The helpers here build temporary workspaces, capture link-aware snapshots, and
run the pinned Lading revision. They live apart from the test cases so each
file stays within the repository's line limit and the case table reads as a
specification rather than as setup code.
"""

from __future__ import annotations

import dataclasses as dc
import os
import stat
import subprocess
import tomllib
from collections.abc import Sequence
from pathlib import Path

import pytest

from scripts.bump_version import build_lading_command

WORKSPACE_VERSION = "0.1.0"
TARGET_VERSION = "0.2.0"
OUTSIDE_VERSION = "9.9.9"
LADING_TIMEOUT_SECONDS = 300


@dc.dataclass(frozen=True)
class Entry:
    """One filesystem entry captured without following links."""

    kind: str
    content: bytes | None = None
    target: str | None = None


@dc.dataclass(frozen=True)
class BumpResult:
    """The observed outcome of one Lading invocation."""

    returncode: int
    stderr: str


def snapshot(root: Path) -> dict[str, Entry]:
    """Return every entry under *root*, keyed by POSIX relative path."""
    entries: dict[str, Entry] = {}
    pending = [root]
    while pending:
        directory = pending.pop()
        for child in sorted(directory.iterdir()):
            relative = child.relative_to(root).as_posix()
            result = child.lstat()
            if stat.S_ISLNK(result.st_mode):
                entries[relative] = Entry("symlink", target=os.readlink(child))
            elif stat.S_ISDIR(result.st_mode):
                entries[relative] = Entry("directory")
                pending.append(child)
            elif stat.S_ISREG(result.st_mode):
                entries[relative] = Entry("file", content=child.read_bytes())
            else:
                entries[relative] = Entry("other")
    return entries


def outside_entries(tree: dict[str, Entry]) -> dict[str, Entry]:
    """Return the entries belonging to the outside sentinel tree."""
    return {
        path: entry
        for path, entry in tree.items()
        if path == "outside" or path.startswith("outside/")
    }


def make_symlink(link: Path, target: Path, *, directory: bool) -> None:
    """Create a symlink, or skip the case when the platform refuses."""
    try:
        link.symlink_to(target, target_is_directory=directory)
    except (OSError, NotImplementedError) as exc:
        pytest.skip(f"symbolic links are unavailable: {exc}")


def write_root(root: Path, members: Sequence[str]) -> None:
    """Write a workspace manifest declaring *members* and a shared version."""
    declared = ", ".join(f'"{member}"' for member in members)
    root.joinpath("Cargo.toml").write_text(
        "[workspace]\n"
        f"members = [{declared}]\n"
        'resolver = "2"\n'
        "\n"
        "[workspace.package]\n"
        f'version = "{WORKSPACE_VERSION}"\n',
        encoding="utf-8",
    )


def write_member(root: Path, name: str, *, dependency: str | None = None) -> None:
    """Write a minimal member crate with an optional internal dependency."""
    directory = root / name
    (directory / "src").mkdir(parents=True, exist_ok=True)
    (directory / "src" / "lib.rs").write_text("", encoding="utf-8")
    manifest = [
        "[package]",
        f'name = "{name}"',
        f'version = "{WORKSPACE_VERSION}"',
        'edition = "2021"',
    ]
    if dependency is not None:
        manifest.extend(
            [
                "",
                "[dependencies]",
                f'{dependency} = {{ path = "../{dependency}", '
                f'version = "{WORKSPACE_VERSION}" }}',
            ]
        )
    (directory / "Cargo.toml").write_text(
        "\n".join(manifest) + "\n", encoding="utf-8"
    )


def write_documentation(root: Path) -> None:
    """Write the configured documentation targets and their TOML fences."""
    root.joinpath("lading.toml").write_text(
        "[bump.documentation]\n"
        'globs = ["README.md", "docs/users-guide.md"]\n',
        encoding="utf-8",
    )
    root.joinpath("README.md").write_text(
        "# Demo\n\n"
        "```toml\n"
        "[package]\n"
        'name = "alpha"\n'
        f'version = "{WORKSPACE_VERSION}"\n'
        "```\n",
        encoding="utf-8",
    )
    docs = root / "docs"
    docs.mkdir()
    docs.joinpath("users-guide.md").write_text(
        "# Guide\n\n"
        "```toml\n"
        "[dependencies]\n"
        f'alpha = "{WORKSPACE_VERSION}"\n'
        "```\n",
        encoding="utf-8",
    )


def write_outside(tmp_path: Path) -> None:
    """Write the sentinel tree that no bump may touch."""
    outside = tmp_path / "outside"
    (outside / "docs").mkdir(parents=True)
    (outside / "src").mkdir()
    (outside / "src" / "lib.rs").write_text("", encoding="utf-8")
    outside.joinpath("Cargo.toml").write_text(
        "[package]\n"
        'name = "outside"\n'
        f'version = "{OUTSIDE_VERSION}"\n'
        'edition = "2021"\n',
        encoding="utf-8",
    )
    outside.joinpath("README.md").write_text(
        "```toml\n"
        "[package]\n"
        f'version = "{OUTSIDE_VERSION}"\n'
        "```\n",
        encoding="utf-8",
    )
    (outside / "docs" / "users-guide.md").write_text(
        f'alpha = "{OUTSIDE_VERSION}"\n', encoding="utf-8"
    )


def read_version(manifest: Path) -> str:
    """Return the workspace version or a member package version."""
    document = tomllib.loads(manifest.read_text(encoding="utf-8"))
    if "workspace" in document:
        return str(document["workspace"]["package"]["version"])
    return str(document["package"]["version"])


def run_bump(root: Path, *, dry_run: bool, cargo_home: Path) -> BumpResult:
    """Run the pinned Lading bump against *root* in an isolated Cargo home."""
    completed = subprocess.run(
        build_lading_command(TARGET_VERSION, root, dry_run=dry_run),
        check=False,
        capture_output=True,
        text=True,
        timeout=LADING_TIMEOUT_SECONDS,
        env={
            **os.environ,
            "CARGO_HOME": str(cargo_home),
            "CARGO_NET_OFFLINE": "true",
        },
    )
    return BumpResult(completed.returncode, completed.stderr)