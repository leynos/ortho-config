//! Named module controls and generated language-equivalent trees on disk.

use super::controls::refusal;
use super::source::count_error_kinds_under;
use super::staged::{staged_root, staged_tree};
use anyhow::{Result, ensure};
use camino::Utf8PathBuf;
use proptest::prelude::*;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Trees {
    shared: BTreeMap<String, String>,
    cases: BTreeMap<String, BTreeMap<String, String>>,
}

/// Stage a named regression, leaving dedicated trees to the original walker.
pub(super) fn named_control(name: &str) -> Result<Option<String>> {
    let trees: Trees = toml::from_str(include_str!(
        "../../fixtures/clap_publication/module_cases.toml"
    ))?;
    let Some(files) = trees.cases.get(name) else {
        return Ok(None);
    };
    let (directory, tree) = staged_tree()?;
    for (path, contents) in files {
        let source = trees.shared.get(contents).unwrap_or(contents);
        tree.write(path.as_str(), source)?;
    }
    Ok(Some(refusal(
        count_error_kinds_under(staged_root(&directory)?).map(|_| ()),
    )))
}

/// Exercise identical files with one conditional hop, then an unreachable decoy.
fn exercise_chain(
    (depth, hop): (usize, usize),
    count: usize,
    raw: &str,
    nested: bool,
) -> Result<()> {
    let (directory, tree) = staged_tree()?;
    let root = staged_root(&directory)?;
    let mut parent = Utf8PathBuf::new();
    let mut file = Utf8PathBuf::from("lib.rs");
    let mut changed = None;
    for index in 0..depth {
        let module = format!("level{index}");
        let declaration = format!("mod {raw}{module};");
        tree.write(&file, &declaration)?;
        if index == hop {
            changed = Some((file.clone(), declaration));
        }
        file = parent.join(format!("{module}.rs"));
        parent.push(module);
        tree.create_dir(&parent)?;
    }
    let variants = (0..count)
        .map(|n| format!("V{n}"))
        .collect::<Vec<_>>()
        .join(",");
    let inventory = format!("pub enum {raw}ErrorKind {{ {variants} }}");
    tree.write(&file, &inventory)?;
    ensure!(
        count_error_kinds_under(root)? == count,
        "clean chain must report {count} variants"
    );
    let (altered, declaration) = changed.ok_or_else(|| anyhow::anyhow!("missing hop {hop}"))?;
    let gate = if nested {
        format!("#[{raw}cfg_attr(all(), cfg_attr(all(), cfg(any())))]")
    } else {
        format!("#[{raw}cfg(any())]")
    };
    tree.write(altered, format!("{gate}\n{declaration}"))?;
    let reason = refusal(count_error_kinds_under(root).map(|_| ()));
    ensure!(
        reason.contains("does not unconditionally compile it"),
        "wrong hop refusal: {reason}"
    );
    // The auditor checks uniqueness before reachability. A second top-level
    // declaration therefore has its own refusal, even in an unreachable file.
    tree.write("decoy.rs", inventory)?;
    let duplicate = refusal(count_error_kinds_under(root).map(|_| ()));
    ensure!(
        duplicate.contains("expected exactly one top-level ErrorKind"),
        "wrong duplicate refusal: {duplicate}"
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

    #[test]
    fn raw_and_plain_chains_agree(
        (depth, hop) in (1usize..=5).prop_flat_map(|depth| (Just(depth), 0..depth)),
        count in 1usize..=20,
        nested in any::<bool>(),
    ) {
        for spelling in ["", "r#"] {
            exercise_chain((depth, hop), count, spelling, nested).map_err(|error| TestCaseError::fail(format!("{error:#}")))?;
        }
    }
}
