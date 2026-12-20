//! Integration tests for post-merge hook functionality.
//!
//! Validates that structs with `#[ortho_config(post_merge_hook)]` invoke the
//! `PostMergeHook::post_merge` method after `merge_from_layers` completes, and
//! that the `PostMergeContext` provides accurate metadata about the merge.

use anyhow::{Result, ensure};
use camino::Utf8PathBuf;
use ortho_config::{MergeComposer, OrthoConfig, OrthoResult, PostMergeContext, PostMergeHook};
use rstest::rstest;
use serde::Deserialize;
use serde_json::json;

#[path = "support/to_anyhow.rs"]
mod to_anyhow;
use to_anyhow::ToAnyhow as _;

/// Sample config with a post-merge hook that normalizes empty strings to None.
#[derive(Debug, Deserialize, OrthoConfig)]
#[ortho_config(prefix = "HOOK_TEST_", post_merge_hook)]
struct HookSample {
    #[expect(
        dead_code,
        reason = "Required for JSON deserialization but not read in tests"
    )]
    name: String,
    preamble: Option<String>,
}

impl PostMergeHook for HookSample {
    fn post_merge(&mut self, _ctx: &PostMergeContext) -> OrthoResult<()> {
        // Normalize whitespace-only preambles to None
        if self
            .preamble
            .as_ref()
            .is_some_and(|text| text.trim().is_empty())
        {
            self.preamble = None;
        }
        Ok(())
    }
}

/// Sample config with a post-merge hook that uses context information.
#[derive(Debug, Deserialize, OrthoConfig)]
#[ortho_config(prefix = "CTX_TEST_", post_merge_hook)]
struct ContextAwareSample {
    #[expect(
        dead_code,
        reason = "Required for JSON deserialization but not read in tests"
    )]
    value: String,
    cli_was_present: bool,
    file_count: usize,
}

impl PostMergeHook for ContextAwareSample {
    fn post_merge(&mut self, ctx: &PostMergeContext) -> OrthoResult<()> {
        self.cli_was_present = ctx.has_cli_input();
        self.file_count = ctx.loaded_files().len();
        Ok(())
    }
}

fn merge_hook_sample(composer: MergeComposer) -> Result<HookSample> {
    HookSample::merge_from_layers(composer.layers()).to_anyhow()
}

fn merge_context_aware_sample(composer: MergeComposer) -> Result<ContextAwareSample> {
    ContextAwareSample::merge_from_layers(composer.layers()).to_anyhow()
}

#[rstest]
#[case::whitespace("   ", None, "whitespace-only preamble should be normalized to None")]
#[case::empty("", None, "empty string preamble should be normalized to None")]
#[case::valid("Hello!", Some("Hello!"), "valid preamble should be preserved")]
fn post_merge_hook_normalizes_preamble(
    #[case] input_preamble: &str,
    #[case] expected: Option<&str>,
    #[case] error_msg: &str,
) -> Result<()> {
    let mut composer = MergeComposer::new();
    composer.push_defaults(json!({ "name": "Test", "preamble": input_preamble }));

    let config = merge_hook_sample(composer)?;
    ensure!(
        config.preamble.as_deref() == expected,
        "{error_msg}, got {:?}",
        config.preamble
    );
    Ok(())
}

/// Layer configuration for context-aware tests.
#[derive(Clone, Copy)]
enum LayerConfig {
    CliOnly,
    EnvOnly,
    TwoFiles,
    EnvAndCli,
}

fn setup_context_aware_composer(layer_config: LayerConfig) -> MergeComposer {
    let mut composer = MergeComposer::new();
    composer.push_defaults(json!({
        "value": "default",
        "cli_was_present": false,
        "file_count": 0
    }));
    match layer_config {
        LayerConfig::CliOnly => {
            composer.push_cli(json!({ "value": "from_cli" }));
        }
        LayerConfig::EnvOnly => {
            composer.push_environment(json!({ "value": "from_env" }));
        }
        LayerConfig::TwoFiles => {
            composer.push_file(
                json!({ "value": "file1" }),
                Some(Utf8PathBuf::from("/etc/config.toml")),
            );
            composer.push_file(
                json!({ "value": "file2" }),
                Some(Utf8PathBuf::from("/home/user/.config.toml")),
            );
        }
        LayerConfig::EnvAndCli => {
            composer.push_environment(json!({ "value": "env" }));
            composer.push_cli(json!({ "value": "cli" }));
        }
    }
    composer
}

#[rstest]
#[case::with_cli(
    LayerConfig::CliOnly,
    true,
    "cli_was_present should be true when CLI layer is added"
)]
#[case::without_cli(
    LayerConfig::EnvOnly,
    false,
    "cli_was_present should be false when no CLI layer is added"
)]
fn post_merge_context_detects_cli_input(
    #[case] layer_config: LayerConfig,
    #[case] expected: bool,
    #[case] error_msg: &str,
) -> Result<()> {
    let composer = setup_context_aware_composer(layer_config);
    let config = merge_context_aware_sample(composer)?;
    ensure!(config.cli_was_present == expected, "{error_msg}");
    Ok(())
}

#[rstest]
#[case::two_files(
    LayerConfig::TwoFiles,
    2,
    "file_count should be 2 when two files are loaded"
)]
#[case::zero_files(
    LayerConfig::EnvAndCli,
    0,
    "file_count should be 0 when no files are loaded"
)]
fn post_merge_context_counts_file_layers(
    #[case] layer_config: LayerConfig,
    #[case] expected: usize,
    #[case] error_msg: &str,
) -> Result<()> {
    let composer = setup_context_aware_composer(layer_config);
    let config = merge_context_aware_sample(composer)?;
    ensure!(
        config.file_count == expected,
        "{error_msg}, got {}",
        config.file_count
    );
    Ok(())
}

#[derive(Debug, Default, Deserialize, serde::Serialize, clap::Parser, OrthoConfig)]
#[command(name = "steps")]
#[ortho_config(prefix = "HOOK_STEPS_", post_merge_hook)]
struct Steps {
    #[arg(long)]
    #[ortho_config(cli_default_as_absent)]
    mode: Option<String>,
    #[arg(long)]
    format: Option<String>,
    #[arg(skip)]
    #[ortho_config(skip_cli)]
    #[serde(skip)]
    calls: usize,
}

impl PostMergeHook for Steps {
    fn post_merge(&mut self, ctx: &PostMergeContext) -> OrthoResult<()> {
        self.calls += 1;
        if self.format.as_deref() == Some("json") && self.mode.as_deref() != Some("skipped") {
            return Err(ortho_config::OrthoError::Validation {
                key: "format".into(),
                message: "JSON requires skipped mode".into(),
            }
            .into());
        }
        self.mode = Some(format!(
            "{}:{}:{}",
            ctx.prefix(),
            ctx.loaded_files().len(),
            ctx.has_cli_input()
        ));
        Ok(())
    }
}

#[rstest]
#[case(Some("skipped"), true)]
#[case(Some("all"), false)]
#[case(None, true)]
fn match_aware_hooks_see_file_and_cli(
    #[case] mode: Option<&str>,
    #[case] valid: bool,
) -> Result<()> {
    use clap::{CommandFactory, FromArgMatches};
    use ortho_config::{
        MapEnv, SubcommandCliMatches, SubcommandFileContext,
        load_and_merge_subcommand_for_with_matches_with_sources_at,
    };
    let root = tempfile::tempdir()?;
    let dir = cap_std::fs::Dir::open_ambient_dir(root.path(), cap_std::ambient_authority())?;
    dir.write(".hook_steps.toml", "[cmds.steps]\nformat='json'")?;
    let args = mode.map_or_else(|| vec!["steps"], |value| vec!["steps", "--mode", value]);
    let matches = Steps::command().try_get_matches_from(args)?;
    let cli = Steps::from_arg_matches(&matches)?;
    let env = MapEnv::new().with_var("HOOK_STEPS_CMDS_STEPS_MODE", "skipped");
    let result = load_and_merge_subcommand_for_with_matches_with_sources_at(
        &SubcommandCliMatches::new(&cli, &matches),
        SubcommandFileContext::new(root.path(), &env),
        std::sync::Arc::new(env.clone()),
    );
    if valid {
        let merged = result.to_anyhow()?;
        ensure!(merged.calls == 1, "hook count was {}", merged.calls);
        let expected = format!("HOOK_STEPS_:1:{}", mode.is_some());
        ensure!(
            merged.mode.as_ref() == Some(&expected),
            "unexpected context: {merged:?}"
        );
    } else {
        ensure!(result.is_err_and(|err|matches!(err.as_ref(),ortho_config::OrthoError::Validation{key,..} if key=="format")), "hook validation must propagate");
    }
    Ok(())
}

#[test]
fn process_backed_merge_invokes_the_hook_once() -> Result<()> {
    use clap::{CommandFactory, FromArgMatches};
    use ortho_config::SubcmdConfigMerge;
    let matches = Steps::command()
        .try_get_matches_from(["steps", "--mode", "skipped", "--format", "json"])?;
    let cli = Steps::from_arg_matches(&matches)?;
    for result in [
        cli.load_and_merge_with_matches(&matches),
        cli.load_and_merge(),
    ] {
        ensure!(result.to_anyhow()?.calls == 1, "one hook call per merge");
    }
    Ok(())
}
