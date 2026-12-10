//! Parsing one process-table row from `ps`.
//!
//! The parser is platform-neutral so its property test runs on every Unix
//! host, including the Linux hosts that use `/proc` for their scans. A row
//! carries a process identifier, its parent, its process group, and a state
//! character. Rows with a missing field are ignored rather than guessed.

use super::{ProcessEntry, ProcessState};

/// Parse one `pid ppid pgid stat` row.
pub(super) fn parse_process_entry(line: &str) -> Option<ProcessEntry> {
    let mut fields = line.split_whitespace();
    let process_id = fields.next()?.parse().ok()?;
    let parent = fields.next()?.parse().ok()?;
    let group = fields.next()?.parse().ok()?;
    let state = ProcessState::new(fields.next()?.chars().next()?);
    Some(ProcessEntry {
        process_id,
        parent,
        group,
        state,
    })
}

#[cfg(test)]
mod tests {
    //! The `ps` row parser over generated valid and incomplete rows.

    use super::parse_process_entry;
    use proptest::prelude::*;

    /// A four-field row yields one process entry.
    #[test]
    fn a_process_row_yields_its_parent_group_and_state() {
        let entry = parse_process_entry("  123  45  45  S").expect("the row should parse");
        assert_eq!(entry.process_id, 123, "the row keeps its process ID");
        assert_eq!(entry.parent, 45, "the row keeps its parent ID");
        assert_eq!(entry.group, 45, "the row keeps its group ID");
        assert!(entry.state.is_live(), "the row keeps its live state");
    }

    /// A row without all four fields is ignored.
    #[test]
    fn an_incomplete_row_is_ignored() {
        assert!(
            parse_process_entry("123 45").is_none(),
            "a row without a group or state should be ignored",
        );
        assert!(
            parse_process_entry("123 45 45").is_none(),
            "a row without a state should be ignored",
        );
        assert!(
            parse_process_entry("garbage").is_none(),
            "a row without numeric fields should be ignored",
        );
    }

    proptest! {
        /// A valid row round-trips each field through arbitrary whitespace.
        #[test]
        fn a_valid_row_round_trips(
            process_id in any::<u32>(),
            parent in any::<u32>(),
            group in any::<i32>(),
            state in proptest::sample::select(vec!['R', 'S', 'D', 'T', 't', 'Z', 'X', 'I']),
            indent in " {0,3}",
            separator in " {1,3}",
        ) {
            let row = format!(
                "{indent}{process_id}{separator}{parent}{separator}{group}{separator}{state}",
            );
            let entry = parse_process_entry(&row).expect("a four-field row should parse");
            prop_assert_eq!(entry.process_id, process_id);
            prop_assert_eq!(entry.parent, parent);
            prop_assert_eq!(entry.group, group);
        }

        /// A row with fewer than four fields is ignored.
        #[test]
        fn an_incomplete_row_returns_none(
            first in any::<u32>(),
            second in any::<u32>(),
            third in any::<u32>(),
            fields in 0usize..3,
        ) {
            let mut parts = vec![first.to_string(), second.to_string(), third.to_string()];
            parts.truncate(fields);
            let row = parts.join(" ");
            prop_assert!(
                parse_process_entry(&row).is_none(),
                "a row with {fields} fields should be ignored: {row:?}",
            );
        }
    }
}
