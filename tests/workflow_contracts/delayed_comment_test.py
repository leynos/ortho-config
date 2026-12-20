"""Keep the delayed comment dispatcher aligned with the shared workflow."""

import re

from sccache_workflows import workflow_documents


def test_delayed_comment_delegates_typed_inputs() -> None:
    """Keep validation in the pinned workflow and pass the message unchanged."""
    workflow = workflow_documents()["delayed-pr-comment.yml"]
    # PyYAML interprets the unquoted on key as a YAML 1.1 boolean.
    inputs = workflow[True]["workflow_dispatch"]["inputs"]
    assert {key: item["type"] for key, item in inputs.items()} == {
        "pr_number": "number",
        "delay_minutes": "number",
        "message": "string",
    }
    assert set(workflow["jobs"]) == {"delayed-comment"}
    job = workflow["jobs"]["delayed-comment"]
    assert set(job) == {"uses", "permissions", "with"}
    assert job["permissions"] == {"pull-requests": "write"}
    assert re.fullmatch(
        r"leynos/shared-actions/\.github/workflows/delayed-pr-comment\.yml@[0-9a-f]{40}",
        job["uses"],
    )
    assert job["with"] == {
        "pr_number": "${{ format('{0}', inputs.pr_number) }}",
        "delay_minutes": "${{ format('{0}', inputs.delay_minutes) }}",
        "message": "${{ inputs.message }}",
    }
