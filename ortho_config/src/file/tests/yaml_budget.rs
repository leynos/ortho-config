//! Resource admission at the shared inline and file YAML parser boundary.

use super::{TestRoot, test_root};
use crate::file::{SaphyrYaml, load_config_file};
use anyhow::{Result, ensure};
use camino::Utf8PathBuf;
use figment::Provider;
use rstest::rstest;

#[rstest]
#[case::depth(31, "Depth", |n| format!("items: {}0{}", "[".repeat(n), "]".repeat(n)))]
#[case::replays(32, "alias expansion limit", |n| format!("key: &key 1\nitems:\n{}", "  - *key\n".repeat(n)))]
#[case::anchors(64, "Anchors", |n| {
    use std::fmt::Write as _;
    let mut text = String::new();
    for i in 0..n {
        writeln!(text, "key{i}: &a{i} 1").expect("writing to a String");
    }
    text
})]
#[case::nodes(16_381, "Nodes", |n| format!("items:\n{}", "  - 1\n".repeat(n)))]
#[case::recorded(4094, "RecordedAnchorEvents", |n| format!("items: &a\n{}", "  - 1\n".repeat(n)))]
#[case::retained_bytes(262_144, "RecordedAnchorBytes", |n| {
    // An escape forces owned text. Plain borrowed scalars do not charge copies.
    format!("value: &a \"{}\\n\"", "a".repeat(n - 1))
})]
#[case::amplification(254, "alias replay limit", |n| {
    // Each replay also emits the opening and closing sequence events.
    format!("items: &a\n{}copies:\n{}", "  - 1\n".repeat(n), "  - *a\n".repeat(32))
})]
#[case::aliases(256, "Aliases", |n| {
    use std::fmt::Write as _;
    let mut text = String::new();
    for i in 0..9 {
        writeln!(text, "key{i}: &a{i} 1").expect("writing to a String");
    }
    text.push_str("copies:\n");
    // Each anchor is used at most 32 times, its own expansion ceiling.
    let uses = (0..9).flat_map(|anchor| std::iter::repeat_n(anchor, 32));
    for anchor in uses.take(n) {
        writeln!(text, "  - *a{anchor}").expect("writing to a String");
    }
    text
})]
// Empty sequences cost two events and one node, so events run out first. The
// document has nine events besides its items; the scalars make up the count.
#[case::events(32_768, "Events", |n| {
    format!(
        "items:\n{}{}",
        "  - []\n".repeat(16_379),
        "  - 0\n".repeat(n - 2 * 16_379 - 9)
    )
})]
fn yaml_budget_boundaries(
    test_root: Result<TestRoot>,
    #[case] limit: usize,
    #[case] expected: &str,
    #[case] document: fn(usize) -> String,
) -> Result<()> {
    let root = test_root?;
    let path = Utf8PathBuf::from_path_buf(root.root.join("budget.yaml"))
        .map_err(|_| anyhow::anyhow!("expected UTF-8 fixture path"))?;
    for count in [limit, limit + 1] {
        let text = document(count);
        root.dir.write("budget.yaml", &text)?;
        for provider in [SaphyrYaml::file(&path), SaphyrYaml::string(&path, &text)] {
            if count == limit {
                provider.data()?;
            } else {
                let error = provider.data().expect_err("accepted excess YAML work");
                let message = error.to_string();
                ensure!(message.contains("budget.yaml"), "missing file in {message}");
                ensure!(
                    message.contains(expected) && message.contains("line "),
                    "unexpected error {message}"
                );
            }
        }
    }
    Ok(())
}

// serde-saphyr's default ratio check would refuse this document.
#[test]
fn many_reuses_of_few_anchors_are_admitted() -> Result<()> {
    use std::fmt::Write as _;
    let mut text = String::new();
    for i in 0..9 {
        writeln!(text, "key{i}: &a{i} 1")?;
    }
    text.push_str("copies:\n");
    for i in 0..9 {
        text.push_str(&format!("  - *a{i}\n").repeat(12));
    }
    SaphyrYaml::string("budget.yaml", text).data()?;
    Ok(())
}

// A single plain scalar this long is inline only, past the loader's one MiB; the
// key contributes five of the two MiB of scalar text.
#[rstest]
#[case::at_ceiling(0, true)]
#[case::one_over(1, false)]
fn scalar_bytes_boundary(#[case] excess: usize, #[case] admitted: bool) -> Result<()> {
    let length = 2 * 1024 * 1024 - "value".len() + excess;
    let text = format!("value: {}\n", "a".repeat(length));
    match SaphyrYaml::string("budget.yaml", text).data() {
        Ok(_) => ensure!(admitted, "accepted excess scalar text"),
        Err(error) => {
            let message = error.to_string();
            ensure!(
                !admitted && message.contains("ScalarBytes"),
                "unexpected error {message}"
            );
        }
    }
    Ok(())
}

// Replayed scalars are charged again, so a small file can reach the ceiling.
#[rstest]
fn aliases_take_a_small_file_over_the_scalar_ceiling(test_root: Result<TestRoot>) -> Result<()> {
    let root = test_root?;
    let text = format!(
        "value: &a {}\ncopies:\n{}",
        "a".repeat(200_000),
        "  - *a\n".repeat(11)
    );
    root.dir.write("budget.yaml", &text)?;
    let error =
        load_config_file(&root.root.join("budget.yaml")).expect_err("accepted excess scalar text");
    let message = error.to_string();
    ensure!(
        message.contains("ScalarBytes"),
        "unexpected error {message}"
    );
    Ok(())
}
