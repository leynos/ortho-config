//! `ps` queries for Unix targets without `/proc`.
//!
//! Every query runs through the shared runner so it is bounded by the
//! remaining teardown budget. The caller decides whether a non-zero status is
//! the established no-match result or a query error.

use super::{ProcessEntry, ProcessState};
use std::io;
use std::process::{Command, Output};
use std::time::Instant;

/// Run `ps` with `arguments` under the remaining teardown budget.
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
pub(super) fn snapshot(deadline: Instant) -> io::Result<Vec<ProcessEntry>> {
    let output = run_ps(&["-A", "-o", "pid=,ppid=,pgid=,sid=,stat="], deadline)?;
    let table = ps_table(&output)?;
    Ok(table.lines().filter_map(parse_process_entry).collect())
}

/// Parse one `pid ppid pgid sid stat` row.
fn parse_process_entry(line: &str) -> Option<ProcessEntry> {
    let mut fields = line.split_whitespace();
    let process_id = fields.next()?.parse().ok()?;
    let parent = fields.next()?.parse().ok()?;
    let group = fields.next()?.parse().ok()?;
    let session = fields.next()?.parse().ok()?;
    let state = ProcessState::new(fields.next()?.chars().next()?);
    Some(ProcessEntry {
        process_id,
        parent,
        group,
        session,
        state,
    })
}

#[cfg(test)]
mod tests {
    //! The `ps` row parser.

    use super::parse_process_entry;

    /// A five-field row yields one process entry.
    #[test]
    fn a_process_row_yields_its_parent_group_session_and_state() {
        let entry = parse_process_entry("  123  45  45  67  S").expect("the row should parse");
        assert_eq!(entry.process_id, 123, "the row keeps its process ID");
        assert_eq!(entry.parent, 45, "the row keeps its parent ID");
        assert_eq!(entry.group, 45, "the row keeps its group ID");
        assert_eq!(entry.session, 67, "the row keeps its session ID");
        assert!(entry.state.is_live(), "the row keeps its live state");
    }

    /// A row without all five fields is ignored.
    #[test]
    fn an_incomplete_row_is_ignored() {
        assert!(
            parse_process_entry("123 45").is_none(),
            "a row without a group, session, or state should be ignored",
        );
        assert!(
            parse_process_entry("123 45 45").is_none(),
            "a row without a session or state should be ignored",
        );
        assert!(
            parse_process_entry("123 45 45 67").is_none(),
            "a row without a state should be ignored",
        );
        assert!(
            parse_process_entry("garbage").is_none(),
            "a row without numeric fields should be ignored",
        );
    }
}
