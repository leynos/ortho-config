//! Parent-link traversal for Unix supervisor-tree scans.
//!
//! The walk is pure: it takes one process-table snapshot and returns every
//! process identifier reachable from the root through parent links. The
//! property test below checks it against an independent ancestor-chain model
//! over generated forests, so the traversal cannot silently add, lose, or
//! include the root itself.

use std::collections::{HashMap, HashSet};

use super::{ProcessId, ProcessState};

/// One process-table row.
#[derive(Debug, Clone, Copy)]
pub(super) struct ProcessEntry {
    /// The process identifier.
    pub(super) process_id: u32,
    /// The parent process identifier.
    pub(super) parent: u32,
    /// The process-group identifier; kernel threads report zero.
    pub(super) group: i32,
    /// The process state.
    pub(super) state: ProcessState,
}

/// Every process identifier reachable from `root` through parent links.
pub(super) fn descendants(entries: &[ProcessEntry], root: ProcessId) -> Vec<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for entry in entries {
        children
            .entry(entry.parent)
            .or_default()
            .push(entry.process_id);
    }
    let mut seen = HashSet::new();
    let mut frontier = vec![root.raw()];
    let mut found = Vec::new();
    while let Some(parent) = frontier.pop() {
        for child in children.get(&parent).into_iter().flatten().copied() {
            if seen.insert(child) {
                found.push(child);
                frontier.push(child);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    //! The traversal against an independent ancestor-chain oracle.

    use super::{ProcessEntry, descendants};
    use super::{ProcessId, ProcessState};
    use proptest::prelude::*;
    use std::collections::HashSet;

    /// The parent chain from `process_id` reaches `root`.
    fn reaches(parent_of: &[u32], process_id: u32, root: u32) -> bool {
        let mut cursor = process_id;
        for _ in 0..=parent_of.len() {
            if cursor == root {
                return true;
            }
            let next = parent_of.get(cursor as usize).copied().unwrap_or(0);
            if next == 0 {
                return false;
            }
            cursor = next;
        }
        false
    }

    proptest! {
        /// The walked set is exactly the nodes whose parent chain reaches the
        /// root, and it never contains the root or one of its ancestors.
        #[test]
        fn descendants_match_the_ancestor_chain_model(
            parents in proptest::collection::vec(0u32..32, 1..24),
            root_index in 0usize..24,
        ) {
            let count = u32::try_from(parents.len()).expect("the forest size fits u32");
            let mut parent_of = vec![0u32; parents.len() + 1];
            let mut entries = Vec::new();
            for (index, raw_parent) in parents.iter().enumerate() {
                let process_id = u32::try_from(index).expect("the index fits u32") + 1;
                // A parent below the child keeps every generated forest acyclic.
                let parent = (*raw_parent).min(process_id - 1);
                if let Some(slot) = parent_of.get_mut(process_id as usize) {
                    *slot = parent;
                }
                entries.push(ProcessEntry {
                    process_id,
                    parent,
                    group: 1,
                    state: ProcessState::new('S'),
                });
            }
            let root = u32::try_from(root_index)
                .expect("the root index fits u32")
                .min(count - 1)
                + 1;
            let found: HashSet<u32> = descendants(&entries, ProcessId::new(root))
                .into_iter()
                .collect();

            let expected: HashSet<u32> = (1..=count)
                .filter(|process_id| reaches(&parent_of, *process_id, root))
                .collect();
            let mut expected_set = expected;
            expected_set.remove(&root);
            prop_assert_eq!(
                &found,
                &expected_set,
                "the walk returns exactly the reachable set",
            );
            prop_assert!(!found.contains(&root), "the root is not its own descendant");

            let mut ancestor = parent_of.get(root as usize).copied().unwrap_or(0);
            while ancestor != 0 {
                prop_assert!(
                    !found.contains(&ancestor),
                    "the root's ancestor {} is not a descendant",
                    ancestor,
                );
                ancestor = parent_of.get(ancestor as usize).copied().unwrap_or(0);
            }
        }
    }
}
