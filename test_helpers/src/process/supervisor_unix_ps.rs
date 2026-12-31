//! `ps` queries for Unix targets without `/proc`.
//!
//! Every query runs through the shared runner so it is bounded by the
//! remaining teardown budget. The caller decides whether a non-zero status is
//! the established no-match result or a query error.

#[cfg(not(target_os = "linux"))]
use super::ProcessEntry;
#[cfg(not(target_os = "linux"))]
use super::parse::parse_process_entry;
use std::io;
#[cfg(not(target_os = "linux"))]
use std::process::Command;
use std::process::Output;
#[cfg(not(target_os = "linux"))]
use std::time::Instant;

/// Run `ps` with `arguments` under the remaining teardown budget.
#[cfg(not(target_os = "linux"))]
pub(super) fn run_ps(arguments: &[&str], deadline: Instant) -> io::Result<Output> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "process-table query had no budget left",
        ));
    }
    let mut command = Command::new("ps");
    command.args(arguments);
    crate::process::run_with_deadline_until(command, remaining, deadline, "read the process table")
        .map_err(|error| io::Error::other(format!("{error:#}")))
}

/// Read a complete process table, rejecting a failed query.
pub(super) fn ps_table(output: &Output) -> io::Result<String> {
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    Err(io::Error::other(format!(
        "reading the process table failed with {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim(),
    )))
}

/// Whether `ps` reported the established no-match result.
///
/// A normal exit code 1 with no output means the PID is absent. A signal
/// termination or a diagnostic-bearing failure is a query error.
pub(super) fn is_no_match(output: &Output) -> bool {
    if output.status.code() != Some(1) {
        return false;
    }
    if !output.stdout.is_empty() {
        return false;
    }
    output.stderr.is_empty()
}

/// Read the process table through `ps`.
#[cfg(not(target_os = "linux"))]
pub(super) fn snapshot(deadline: Instant) -> io::Result<Vec<ProcessEntry>> {
    let output = run_ps(&["-A", "-o", "pid=,ppid=,pgid=,stat="], deadline)?;
    let table = ps_table(&output)?;
    Ok(table.lines().filter_map(parse_process_entry).collect())
}

#[cfg(test)]
mod tests {
    //! `ps` result classification.
    //!
    //! These cases run on Unix targets without `/proc`; they build synthetic
    //! `ps` outputs so the no-match, success, and failure distinctions do not
    //! depend on the host's process table.

    use super::{is_no_match, ps_table};
    use std::os::unix::process::ExitStatusExt;
    use std::process::{ExitStatus, Output};

    /// Build one synthetic `ps` result.
    fn output(code: i32, stdout: &[u8], stderr: &[u8]) -> Output {
        Output {
            status: ExitStatus::from_raw(code << 8),
            stdout: stdout.to_vec(),
            stderr: stderr.to_vec(),
        }
    }

    #[test]
    fn a_no_match_is_exit_one_with_no_output() {
        assert!(
            is_no_match(&output(1, b"", b"")),
            "exit one with no output is the established no-match result",
        );
        assert!(
            !is_no_match(&output(1, b"", b"ps: error")),
            "stderr text makes the result a query error",
        );
        assert!(
            !is_no_match(&output(1, b"123", b"")),
            "stdout makes the result a query error",
        );
        assert!(
            !is_no_match(&output(2, b"", b"")),
            "a non-one exit is a query error",
        );
    }

    #[test]
    fn a_successful_table_is_returned() {
        let table = ps_table(&output(0, b" 1 0 1 S\n", b""))
            .expect("a successful query should return its table");

        assert_eq!(table, " 1 0 1 S\n", "the table is returned verbatim");
    }

    #[test]
    fn a_failed_table_names_the_trimmed_diagnostic() {
        let error = ps_table(&output(1, b"", b"  bad ps  \n"))
            .expect_err("a failed query should be an error");

        assert!(
            error.to_string().contains("bad ps"),
            "the error carries the diagnostic: {error}",
        );
        assert!(
            !error.to_string().contains("  bad ps  "),
            "the diagnostic is trimmed: {error}",
        );
    }
}
