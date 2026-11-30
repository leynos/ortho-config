"""Security regressions for the delegated Lading version bump.

The release helper used to expand `workspace.members` with `Path.glob`,
follow directory symlinks, and rewrite every match in place. A malicious
checkout could therefore use a `../` pattern or a symlinked member to reach an
adjacent manifest when a maintainer ran the documented release command.

These tests drive the pinned Lading revision against temporary workspaces and
prove that a rejected plan changes nothing: every manifest, documentation
fence, and the outside sentinel are byte-identical afterwards. They are opt-in
because `uvx` fetches the pinned revision and Cargo must inspect real
workspaces. Run them with `make test-bump-confinement`.
"""

from __future__ import annotations

import shutil
import tomllib
from collections.abc import Callable
from pathlib import Path

import pytest
from bump_confinement_support import (
    TARGET_VERSION,
    lockfile_versions,
    make_symlink,
    outside_entries,
    read_version,
    run_bump,
    snapshot,
    write_documentation,
    write_lockfile,
    write_member,
    write_outside,
    write_root,
)


@pytest.fixture(name="cargo_home")
def cargo_home_fixture(tmp_path_factory: pytest.TempPathFactory) -> Path:
    """Return a Cargo home outside the snapshotted fixture tree.

    Cargo writes cache files even for a dry run, so a Cargo home inside
    `tmp_path` would make every whole-tree comparison report a change the bump
    did not make.
    """
    return tmp_path_factory.mktemp("cargo-home")


@pytest.fixture(name="workspace")
def workspace_fixture(tmp_path: Path, lading_integration: None) -> Path:
    """Return a valid workspace whose bump targets are all in place."""
    root = tmp_path / "workspace"
    root.mkdir()
    write_root(root, ("alpha", "beta"))
    write_member(root, "alpha", dependency="beta")
    write_member(root, "beta")
    write_documentation(root)
    write_lockfile(root, ("alpha", "beta"))
    write_outside(tmp_path)
    return root


def _case_absolute_member(_tmp: Path, workspace: Path, outside: Path) -> None:
    """Declare the outside directory by absolute path."""
    write_root(workspace, ("alpha", str(outside)))


def _case_parent_traversal(_tmp: Path, workspace: Path, _outside: Path) -> None:
    """Declare a member through a parent-traversing pattern."""
    write_root(workspace, ("alpha", "../outside"))


def _case_symlinked_member(_tmp: Path, workspace: Path, outside: Path) -> None:
    """Point a member directory at the outside tree."""
    make_symlink(workspace / "linked", outside, directory=True)
    write_root(workspace, ("alpha", "linked"))


def _case_literal_symlinked_ancestor(
    _tmp: Path, workspace: Path, outside: Path
) -> None:
    """Reach a member through a symlinked literal ancestor."""
    write_member(outside, "nested")
    make_symlink(workspace / "linked", outside, directory=True)
    write_root(workspace, ("alpha", "linked/nested"))


def _case_wildcard_symlinked_ancestor(
    _tmp: Path, workspace: Path, outside: Path
) -> None:
    """Reach a member through a wildcard matching a symlinked directory."""
    write_member(outside, "nested")
    make_symlink(workspace / "links", outside, directory=True)
    write_root(workspace, ("alpha", "*/nested"))


def _case_manifest_symlink(_tmp: Path, workspace: Path, outside: Path) -> None:
    """Point a later member's manifest at the outside manifest.

    `alpha` stays valid and listed first, so the rejection has to be decided
    against a complete plan rather than before any member was examined.
    """
    manifest = workspace / "beta" / "Cargo.toml"
    manifest.unlink()
    make_symlink(manifest, outside / "Cargo.toml", directory=False)


def _case_in_root_alias(_tmp: Path, workspace: Path, _outside: Path) -> None:
    """Alias one member directory to another inside the workspace."""
    make_symlink(workspace / "alias", workspace / "beta", directory=True)
    write_root(workspace, ("alpha", "alias"))


def _case_dangling_manifest_symlink(
    _tmp: Path, workspace: Path, outside: Path
) -> None:
    """Point a later member's manifest at a missing target."""
    manifest = workspace / "beta" / "Cargo.toml"
    manifest.unlink()
    make_symlink(manifest, outside / "missing" / "Cargo.toml", directory=False)


def _case_manifest_directory(_tmp: Path, workspace: Path, _outside: Path) -> None:
    """Replace a later member's manifest with a directory."""
    manifest = workspace / "beta" / "Cargo.toml"
    manifest.unlink()
    manifest.mkdir()


def _case_symlinked_readme(_tmp: Path, workspace: Path, outside: Path) -> None:
    """Replace a documentation target with a symlink."""
    readme = workspace / "README.md"
    readme.unlink()
    make_symlink(readme, outside / "README.md", directory=False)


def _case_symlinked_docs(_tmp: Path, workspace: Path, outside: Path) -> None:
    """Reach a documentation target through a symlinked directory."""
    shutil.rmtree(workspace / "docs")
    make_symlink(workspace / "docs", outside / "docs", directory=True)


def _case_unmatched_member(_tmp: Path, workspace: Path, _outside: Path) -> None:
    """Declare a member pattern that matches nothing."""
    write_root(workspace, ("alpha", "does-not-exist"))


def _case_missing_manifest(_tmp: Path, workspace: Path, _outside: Path) -> None:
    """Remove a later declared member's manifest."""
    (workspace / "beta" / "Cargo.toml").unlink()


@pytest.mark.parametrize(
    "mutate",
    [
        pytest.param(_case_absolute_member, id="absolute-member"),
        pytest.param(_case_parent_traversal, id="parent-traversal"),
        pytest.param(_case_symlinked_member, id="symlinked-member"),
        pytest.param(
            _case_literal_symlinked_ancestor, id="literal-symlinked-ancestor"
        ),
        pytest.param(
            _case_wildcard_symlinked_ancestor, id="wildcard-symlinked-ancestor"
        ),
        pytest.param(_case_manifest_symlink, id="manifest-symlink"),
        pytest.param(_case_in_root_alias, id="in-root-alias"),
        pytest.param(
            _case_dangling_manifest_symlink, id="dangling-manifest-symlink"
        ),
        pytest.param(_case_manifest_directory, id="manifest-directory"),
        pytest.param(_case_symlinked_readme, id="symlinked-readme"),
        pytest.param(_case_symlinked_docs, id="symlinked-docs"),
        pytest.param(_case_unmatched_member, id="unmatched-member"),
        pytest.param(_case_missing_manifest, id="missing-manifest"),
    ],
)
def test_rejected_bump_writes_nothing(
    mutate: Callable[[Path, Path, Path], None],
    workspace: Path,
    tmp_path: Path,
    cargo_home: Path,
) -> None:
    """A rejected plan must leave every byte of the workspace untouched.

    Every case lists a valid `alpha` before the offending entry, so a valid
    member is always in scope when the rejection is decided. That is what
    makes the unchanged snapshot evidence of whole-plan validation rather
    than of a check that ran before anything was examined.
    """
    mutate(tmp_path, workspace, tmp_path / "outside")
    before = snapshot(tmp_path)
    result = run_bump(workspace, dry_run=False, cargo_home=cargo_home)
    assert result.returncode == 1, (
        f"{mutate.__name__} returned {result.returncode}; stderr:\n"
        f"{result.stderr}"
    )
    assert "Preflight error:" in result.stderr, (
        f"{mutate.__name__} did not report a preflight rejection:\n"
        f"{result.stderr}"
    )
    assert snapshot(tmp_path) == before, (
        f"{mutate.__name__} changed the fixture tree after rejecting the plan"
    )


def test_malformed_member_manifest_is_rejected_without_writes(
    workspace: Path, tmp_path: Path, cargo_home: Path
) -> None:
    """A manifest Cargo cannot parse must fail before any write."""
    (workspace / "beta" / "Cargo.toml").write_text(
        "[package\n", encoding="utf-8"
    )
    before = snapshot(tmp_path)
    result = run_bump(workspace, dry_run=False, cargo_home=cargo_home)
    assert result.returncode != 0, "a malformed member manifest must fail the bump"
    assert snapshot(tmp_path) == before, "no write may precede the parse failure"


def test_live_bump_updates_the_workspace_and_not_the_outside_tree(
    workspace: Path, tmp_path: Path, cargo_home: Path
) -> None:
    """A valid plan rewrites the workspace and every configured fence."""
    before = outside_entries(snapshot(tmp_path))
    result = run_bump(workspace, dry_run=False, cargo_home=cargo_home)
    assert result.returncode == 0, f"live bump failed:\n{result.stderr}"
    assert read_version(workspace / "Cargo.toml") == TARGET_VERSION
    for member in ("alpha", "beta"):
        assert read_version(workspace / member / "Cargo.toml") == TARGET_VERSION
    alpha = tomllib.loads(
        (workspace / "alpha" / "Cargo.toml").read_text(encoding="utf-8")
    )
    assert alpha["dependencies"]["beta"]["version"] == TARGET_VERSION, (
        "the internal path dependency must move with the package version"
    )
    readme = (workspace / "README.md").read_text(encoding="utf-8")
    assert f'version = "{TARGET_VERSION}"' in readme, "README fence must be bumped"
    guide = (workspace / "docs" / "users-guide.md").read_text(encoding="utf-8")
    assert f'alpha = "{TARGET_VERSION}"' in guide, "guide fence must be bumped"
    locked = lockfile_versions(workspace)
    for member in ("alpha", "beta"):
        assert locked[member] == TARGET_VERSION, (
            f"Cargo.lock must be regenerated for {member}"
        )
    assert outside_entries(snapshot(tmp_path)) == before, (
        "a valid bump must not touch the outside sentinel"
    )


def test_dry_run_leaves_the_whole_tree_unchanged(
    workspace: Path, tmp_path: Path, cargo_home: Path
) -> None:
    """A dry run reports the plan without writing any target."""
    before = snapshot(tmp_path)
    result = run_bump(workspace, dry_run=True, cargo_home=cargo_home)
    assert result.returncode == 0, f"dry run failed:\n{result.stderr}"
    assert snapshot(tmp_path) == before, "a dry run must not change any file"


def test_workspace_root_under_a_symlinked_ancestor_is_accepted(
    tmp_path: Path, cargo_home: Path, lading_integration: None
) -> None:
    """Confine the root's ancestry, not the spelling used to reach it."""
    real = tmp_path / "real"
    real.mkdir()
    write_root(real, ("alpha", "beta"))
    write_member(real, "alpha", dependency="beta")
    write_member(real, "beta")
    write_documentation(real)
    write_lockfile(real, ("alpha", "beta"))
    write_outside(tmp_path)
    linked = tmp_path / "linked-root"
    make_symlink(linked, real, directory=True)
    result = run_bump(linked, dry_run=False, cargo_home=cargo_home)
    assert result.returncode == 0, f"symlinked root failed:\n{result.stderr}"
    assert read_version(real / "Cargo.toml") == TARGET_VERSION