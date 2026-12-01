//! Run-time contract for the published CLI spelling opt-out example.
//!
//! The guide promises that `cli_long = "default-target"` with
//! `cli_short = false` accepts the documented long flag and rejects both the
//! kebab-cased plural and the derived `-d`. Each rejection is what makes the
//! test non-vacuous: an implementation that still invented a spelling would
//! answer the withheld flag instead of failing.

use anyhow::{Result, ensure};

use crate::assert_run;
use crate::workspace::{ExampleId, ExampleWorkspace};

/// The example's identifier, shared by its runs.
const ID: ExampleId<'static> = ExampleId("guide-cli-spelling-opt-out");

/// Asserts the flag surface the guide documents for the opt-out example.
pub(super) fn assert_cli_spelling_opt_out_flow(workspace: &mut ExampleWorkspace) -> Result<()> {
    assert_run(workspace, ID, [], "target=None\n")?;
    assert_run(
        workspace,
        ID,
        ["--default-target", "release"],
        "target=Some(\"release\")\n",
    )?;
    for withheld in [["--default-targets", "release"], ["-d", "release"]] {
        let rejected = workspace.run(ID, withheld)?;
        ensure!(
            !rejected.status.success(),
            "a withheld spelling must be rejected, but the parser accepted it; stdout: {}",
            String::from_utf8_lossy(&rejected.stdout)
        );
    }
    Ok(())
}
