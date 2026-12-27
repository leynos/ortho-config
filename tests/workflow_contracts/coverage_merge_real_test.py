"""Run the pinned ``lcov-result-merger`` for real and check what it emits.

The static contract in ``coverage_merge_test.py`` holds the merge step's
commands and replaces ``bun`` with a stub. This module takes that module's
scripts, workflow cases and merger version and runs them with the installed
Bun, checking that records from both reports survive and that a merge with no
records fails.

Each timed run is held to ``MERGER_TIMEOUT_SECONDS``, in a bounded
environment, and its process tree is stopped if it overruns. The session
fixture ``fetched_merger`` downloads the merger before any timed run, under its
own longer deadline, so no test is timed on a cold download.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import collections.abc
import os
import pathlib
import shlex
import signal
import shutil
import subprocess
import time

import pytest

import coverage_merge_test as workflow_contract

#: Maximum time allowed for either real merger execution.
MERGER_TIMEOUT_SECONDS = 180

#: Deadline for downloading the pinned merger, separate from the test limit.
#: Long enough for a slow registry; it exists so a stalled download cannot hang
#: the suite.
FETCH_TIMEOUT_SECONDS = 600

#: Grace period before a timed-out process tree is forcefully stopped.
PROCESS_TERMINATION_GRACE_SECONDS = 5

#: Bun environment values needed for home, cache, temporary files and proxies.
BUN_ENVIRONMENT_ALLOWLIST = (
    "HOME",
    "TMPDIR",
    "BUN_INSTALL",
    "XDG_CACHE_HOME",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "all_proxy",
    "no_proxy",
)

#: Windows environment values needed to launch native executables.
WINDOWS_ENVIRONMENT_ALLOWLIST = ("SYSTEMROOT", "USERPROFILE")

#: Distinct valid LCOV records expected to survive a real merge.
VALID_REPORTS: dict[str, str] = {
    "lcov-serde-saphyr.info": (
        "TN:\nSF:src/serde.rs\nDA:1,1\nend_of_record\n"
    ),
    "lcov-no-serde-saphyr.info": (
        "TN:\nSF:src/no_serde.rs\nDA:2,1\nend_of_record\n"
    ),
}


def _taskkill_process_tree(process: subprocess.Popen[str]) -> None:
    """Stop a Windows process tree by its Bash root process ID."""
    subprocess.run(
        ["taskkill", "/F", "/T", "/PID", str(process.pid)],
        check=False,
        capture_output=True,
        text=True,
    )


def _signal_process_group(process_group_id: int, signal_number: int) -> None:
    """Send one signal to a POSIX process group if it still exists."""
    try:
        os.killpg(process_group_id, signal_number)
    except ProcessLookupError:
        pass


def _request_tree_termination(process: subprocess.Popen[str]) -> None:
    """Request graceful POSIX shutdown or stop the Windows process tree."""
    if os.name == "posix":
        _signal_process_group(process.pid, signal.SIGTERM)
    else:
        _taskkill_process_tree(process)


def _wait_for_tree_grace_period(process: subprocess.Popen[str]) -> None:
    """Wait briefly for the Bash process and captured streams to close."""
    try:
        process.communicate(timeout=PROCESS_TERMINATION_GRACE_SECONDS)
    except subprocess.TimeoutExpired:
        pass


def _force_stop_surviving_tree(process: subprocess.Popen[str]) -> None:
    """Force-stop any process that survived the graceful termination."""
    if os.name == "posix" and _process_group_exists(process.pid):
        _signal_process_group(process.pid, signal.SIGKILL)
    elif os.name != "posix":
        _taskkill_process_tree(process)


def _kill_and_reap_direct_process(process: subprocess.Popen[str]) -> None:
    """Kill and reap Bash if captured streams still have not closed."""
    process.kill()
    process.wait(timeout=PROCESS_TERMINATION_GRACE_SECONDS)
    for stream in (process.stdin, process.stdout, process.stderr):
        if stream is not None:
            stream.close()


def _child_environment(
    path: str,
    parent_environment: collections.abc.Mapping[str, str],
    is_windows: bool,
) -> dict[str, str]:
    """Build the minimal environment needed by Bun and its shell harness."""
    allowed_names = BUN_ENVIRONMENT_ALLOWLIST
    if is_windows:
        allowed_names = tuple(
            dict.fromkeys(
                name.upper()
                for name in (
                    *BUN_ENVIRONMENT_ALLOWLIST,
                    *WINDOWS_ENVIRONMENT_ALLOWLIST,
                )
            )
        )
    environment = {
        name: parent_environment[name]
        for name in allowed_names
        if name in parent_environment
    }
    environment["PATH"] = path
    return environment


def _finish_process_cleanup(process: subprocess.Popen[str]) -> None:
    """Finish waiting after survivors have received a forceful stop."""
    try:
        process.communicate(timeout=PROCESS_TERMINATION_GRACE_SECONDS)
    except subprocess.TimeoutExpired:
        _kill_and_reap_direct_process(process)


def _stop_process_tree(process: subprocess.Popen[str]) -> None:
    """Stop a timed-out Bash process and any merger children it started."""
    _request_tree_termination(process)
    _wait_for_tree_grace_period(process)
    _force_stop_surviving_tree(process)
    _finish_process_cleanup(process)


def _process_group_exists(process_group_id: int) -> bool:
    """Check independently whether any process remains in a POSIX group."""
    try:
        os.killpg(process_group_id, 0)
    except ProcessLookupError:
        return False
    return True


def _run_bash(
    script: str,
    working_directory: pathlib.Path,
    path: str,
    timeout_seconds: float = MERGER_TIMEOUT_SECONDS,
) -> subprocess.CompletedProcess[str]:
    """Run Bash with bounded cleanup for the shell and its descendants."""
    bash_executable = shutil.which("bash")
    if bash_executable is None:
        pytest.skip("bash is required to execute extracted workflow scripts")

    environment = _child_environment(path, os.environ, is_windows=os.name == "nt")
    process = subprocess.Popen(
        [bash_executable],
        cwd=working_directory,
        env=environment,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        start_new_session=os.name == "posix",
        text=True,
    )
    try:
        stdout, stderr = process.communicate(input=script, timeout=timeout_seconds)
    except BaseException:
        _stop_process_tree(process)
        raise
    return subprocess.CompletedProcess(
        process.args, process.returncode, stdout, stderr
    )


@pytest.mark.parametrize("is_windows", (False, True), ids=("posix", "windows"))
def test_child_environment_excludes_unlisted_parent_values(is_windows: bool) -> None:
    """Only Bun, proxy and platform variables enter the child environment."""
    parent_environment = {
        "HOME": "/runner/home",
        "TMPDIR": "/runner/tmp",
        "BUN_INSTALL": "/runner/bun",
        "XDG_CACHE_HOME": "/runner/cache",
        "HTTPS_PROXY": "https://proxy.example",
        "https_proxy": "http://lowercase-proxy.example",
        "CS_ACCESS_TOKEN": "secret-value",
        "UNRELATED_VARIABLE": "unused-value",
        "SYSTEMROOT": "C:\\Windows",
        "USERPROFILE": "C:\\Users\\runner",
    }
    child_path = "/runner/bin"

    actual_environment = _child_environment(
        child_path, parent_environment, is_windows
    )
    expected_environment = {
        "HOME": "/runner/home",
        "TMPDIR": "/runner/tmp",
        "BUN_INSTALL": "/runner/bun",
        "XDG_CACHE_HOME": "/runner/cache",
        "HTTPS_PROXY": "https://proxy.example",
    }
    if is_windows:
        expected_environment.update(
            {"SYSTEMROOT": "C:\\Windows", "USERPROFILE": "C:\\Users\\runner"}
        )
    else:
        expected_environment["https_proxy"] = "http://lowercase-proxy.example"
    expected_environment["PATH"] = child_path

    assert actual_environment == expected_environment, (
        f"expected child environment {expected_environment!r}; "
        f"got {actual_environment!r}"
    )


def _run_real_merger(
    script: str, working_directory: pathlib.Path
) -> subprocess.CompletedProcess[str]:
    """Run an extracted workflow script with the installed Bun executable."""
    bun_executable = shutil.which("bun")
    if bun_executable is None:
        pytest.skip("Bun is required to execute the pinned real merger")
    path = os.pathsep.join(
        (str(pathlib.Path(bun_executable).parent), os.environ.get("PATH", os.defpath))
    )
    return _run_bash(script, working_directory, path)


@pytest.fixture(scope="session")
def fetched_merger(tmp_path_factory: pytest.TempPathFactory) -> None:
    """Fetch the pinned merger before any timed run needs it.

    ``bun x`` downloads a package it has not installed. Inside
    ``MERGER_TIMEOUT_SECONDS`` that download is cold work a test is timed on,
    and stopping it part way leaves a half-installed package behind. This runs
    it once, with the same environment as the timed runs, under
    ``FETCH_TIMEOUT_SECONDS``.
    """
    bun_executable = shutil.which("bun")
    if bun_executable is None:
        return
    working_directory = tmp_path_factory.mktemp("fetch-merger")
    (working_directory / "lcov-fetch.info").write_text(
        "TN:\nSF:src/fetch.rs\nDA:1,1\nend_of_record\n", encoding="utf-8"
    )
    path = os.pathsep.join(
        (str(pathlib.Path(bun_executable).parent), os.environ.get("PATH", os.defpath))
    )
    try:
        subprocess.run(
            [
                bun_executable,
                "x",
                f"lcov-result-merger@{workflow_contract.MERGER_VERSION}",
                "lcov-*.info",
                "merged.info",
            ],
            cwd=working_directory,
            env=_child_environment(path, os.environ, is_windows=os.name == "nt"),
            check=True,
            timeout=FETCH_TIMEOUT_SECONDS,
        )
    except subprocess.TimeoutExpired:
        temporary_directory = os.environ.get("TMPDIR", "/tmp")
        pytest.fail(
            "downloading lcov-result-merger stalled after "
            f"{FETCH_TIMEOUT_SECONDS} s. Bun's folder for it in "
            f"{temporary_directory} (bunx-*-lcov-result-merger@*) may be half "
            "installed and can be deleted.",
            pytrace=False,
        )


_CHILD_DELAY_SECONDS = 4


@pytest.mark.skipif(
    os.name != "posix", reason="the process-group timeout check requires POSIX"
)
def test_timeout_kills_descendant_ignoring_sigterm(tmp_path: pathlib.Path) -> None:
    """Timeout cleanup kills a child that ignores SIGTERM and closes its pipes."""
    marker_path = tmp_path / "surviving-child.txt"
    # The child's delay must dwarf any scheduling delay the test worker sees
    # under xdist load: cleanup has to run well inside it, or the child writes
    # the marker legitimately and the assertion fails spuriously.
    script = (
        f"( trap '' TERM; sleep {_CHILD_DELAY_SECONDS}; "
        f"printf alive > {shlex.quote(str(marker_path))} ) "
        "</dev/null >/dev/null 2>&1 &\n"
        "wait\n"
    )

    with pytest.raises(subprocess.TimeoutExpired):
        _run_bash(
            script,
            tmp_path,
            os.environ.get("PATH", os.defpath),
            timeout_seconds=0.2,
        )

    time.sleep(_CHILD_DELAY_SECONDS + 0.2)
    marker_contents = (
        marker_path.read_text(encoding="utf-8") if marker_path.exists() else None
    )
    assert not marker_path.exists(), (
        f"expected process cleanup to stop the child before it writes; "
        f"got {marker_contents!r}"
    )


@pytest.mark.parametrize(
    "workflow_case", workflow_contract.WORKFLOW_CASES,
    ids=workflow_contract.WORKFLOW_IDS,
)
@pytest.mark.usefixtures("fetched_merger")
def test_real_merger_newline_without_records_fails(
    workflow_case: tuple[str, str], tmp_path: pathlib.Path
) -> None:
    """The pinned merger's newline-only result fails the record guard."""
    workflow_name, job_name = workflow_case
    workflow_contract._prepare_reports(tmp_path)

    result = _run_real_merger(
        workflow_contract._merge_script(workflow_name, job_name), tmp_path
    )

    assert result.returncode != 0, (
        f"expected a report with no coverage records to fail; got "
        f"{result.returncode}: {result.stdout}{result.stderr}"
    )
    merged_output = (tmp_path / "lcov.info").read_text(encoding="utf-8")
    assert merged_output == "\n", (
        f"expected the real merger to emit one newline; got {merged_output!r}"
    )
    error_output = result.stdout + result.stderr
    assert "::error::" in error_output and "lcov.info" in error_output, (
        f"expected a named workflow error annotation; got {error_output!r}"
    )


@pytest.mark.parametrize(
    "workflow_case", workflow_contract.WORKFLOW_CASES,
    ids=workflow_contract.WORKFLOW_IDS,
)
@pytest.mark.usefixtures("fetched_merger")
def test_real_merger_preserves_records_from_both_reports(
    workflow_case: tuple[str, str], tmp_path: pathlib.Path
) -> None:
    """A valid real merge retains distinct records from both input reports."""
    workflow_name, job_name = workflow_case
    for report, contents in VALID_REPORTS.items():
        (tmp_path / report).write_text(contents, encoding="utf-8")

    result = _run_real_merger(
        workflow_contract._merge_script(workflow_name, job_name), tmp_path
    )

    assert result.returncode == 0, (
        f"expected valid reports to merge; got {result.returncode}: "
        f"{result.stdout}{result.stderr}"
    )
    merged_output = (tmp_path / "lcov.info").read_text(encoding="utf-8")
    merged_records = merged_output.split("end_of_record")
    expected_records = {
        "SF:src/serde.rs": "DA:1,1",
        "SF:src/no_serde.rs": "DA:2,1",
    }
    for source_record, data_record in expected_records.items():
        record = next(
            (chunk for chunk in merged_records if source_record in chunk), None
        )
        assert record is not None, (
            f"expected merged output to include {source_record!r}; "
            f"got {merged_output!r}"
        )
        assert data_record in record, (
            f"expected {source_record!r} to retain {data_record!r}; "
            f"got {record!r}"
        )
    assert merged_output.count("end_of_record") == len(expected_records), (
        f"expected one merged record for each input; got {merged_output!r}"
    )
