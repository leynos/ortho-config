"""Pin the expanded lint recipes and Cargo's actual workspace membership."""

import json
import shlex
import subprocess
import tomllib
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]


def test_lint_runs_the_complete_workspace() -> None:
    """Make must pass explicit scope and warning denial to each tool."""
    result = subprocess.run(
        ["make", "--no-print-directory", "-n", "lint"],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
        timeout=60,
    )
    commands = [
        shlex.split(line)
        for line in result.stdout.splitlines()
        if any(
            tool in line for tool in ("cargo doc ", "cargo clippy ", "whitaker --all")
        )
    ]
    rustdoc, clippy, whitaker = commands
    assert "RUSTDOCFLAGS=-D warnings" in rustdoc
    assert rustdoc[rustdoc.index("cargo") :] == [
        "cargo",
        "doc",
        "--workspace",
        "--all-features",
        "--no-deps",
    ]
    assert clippy[clippy.index("cargo") :] == [
        "cargo",
        "clippy",
        "--workspace",
        "--all-targets",
        "--all-features",
        "--",
        "-D",
        "warnings",
    ]
    assert whitaker == [
        "RUSTFLAGS=-D warnings",
        "whitaker",
        "--all",
        "--",
        "--workspace",
        "--all-targets",
        "--all-features",
    ]


def _require_inheritance(path: Path) -> None:
    """Reject a member that opts out of the workspace policy."""
    manifest = tomllib.loads(path.read_text(encoding="utf-8"))
    assert manifest.get("lints", {}).get("workspace") is True, str(path)


def test_every_member_inherits_workspace_lints() -> None:
    """Cargo resolves implicit members and globs alongside explicit entries."""
    result = subprocess.run(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version=1"],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
        timeout=60,
    )
    metadata = json.loads(result.stdout)
    manifests = {p["id"]: Path(p["manifest_path"]) for p in metadata["packages"]}
    assert metadata["workspace_members"]
    for member in metadata["workspace_members"]:
        _require_inheritance(manifests[member])


def test_missing_inheritance_fails(tmp_path: Path) -> None:
    """A member with only local lint settings must fail the policy."""
    manifest = tmp_path / "Cargo.toml"
    manifest.write_text('[lints.rust]\nwarnings = "deny"\n', encoding="utf-8")
    with pytest.raises(AssertionError, match="Cargo.toml"):
        _require_inheritance(manifest)
