//! Step definitions for the off-policy vocabulary scenarios.
//!
//! `rstest-bdd` publishes every compiled step through `inventory`, so a step
//! defined here is discoverable by the scenarios declared in the parent module
//! even though it lives in a separate file. Keeping the steps apart from the
//! scenario state and fixture builders keeps both files below the repository's
//! module-size cap.
//!
//! The `When` step runs the public rule once per scenario and stores its single
//! report; every `Then` step reads only that report, so a scenario states an
//! outcome rather than re-deriving one.

use cargo_orthohelp::policy::rules::vocabulary::check_vocabulary;
use cargo_orthohelp::policy::{PolicyInputs, PolicyMode, PolicyReport, PolicySeverity};
use ortho_config::AgentContext;
use ortho_config::agent_context::PolicyException;
use rstest_bdd_macros::{StepArgs, given, then, when};

use super::{StepResult, VocabularyPolicyContext, build_command, option, path_option, segments};

/// The four replacement spellings one scenario names.
#[derive(Debug, StepArgs)]
struct Replacements {
    /// First replacement.
    first: String,
    /// Second replacement.
    second: String,
    /// Third replacement.
    third: String,
    /// Fourth replacement.
    fourth: String,
}

/// Two leaf command paths.
#[derive(Debug, StepArgs)]
struct LeafCommands {
    /// First leaf command path.
    first: String,
    /// Second leaf command path.
    second: String,
}

/// One command path and one flag name.
#[derive(Debug, StepArgs)]
struct PathAndFlag {
    /// Command path the option belongs to.
    path: String,
    /// Long flag name.
    flag: String,
}

/// One command declaring a valued option.
#[derive(Debug, StepArgs)]
struct ValuedOption {
    /// Command path the option belongs to.
    path: String,
    /// Long flag name.
    flag: String,
    /// Comma-separated declared values.
    values: String,
}

/// One command-scoped exception.
#[derive(Debug, StepArgs)]
struct ScopedException {
    /// Exception kind, `verb` or `flag`.
    kind: String,
    /// Verb or flag name.
    name: String,
    /// Space-joined command path the exception is scoped to.
    scope: String,
}

/// One expected finding, as the feature file states it.
#[derive(Debug, StepArgs)]
struct FindingRow {
    /// Severity name.
    severity: String,
    /// Machine-readable code.
    code: String,
    /// Command path the finding must name.
    path: String,
    /// Canonical replacement the finding must carry.
    replacement: String,
}

#[given("a command surface with leaf commands \"{first}\" and \"{second}\"")]
fn declare_leaf_commands(context: &VocabularyPolicyContext, #[step_args] leaves: LeafCommands) {
    ensure_command(context, &leaves.first);
    ensure_command(context, &leaves.second);
}

#[given("the command \"{path}\" declaring \"{flag}\" with values \"{values}\"")]
fn declare_valued_option(context: &VocabularyPolicyContext, #[step_args] declared: ValuedOption) {
    let values = declared.values.split(',').collect::<Vec<_>>();
    push_input(context, &declared.path, option(&declared.flag, &values));
}

#[given("the command \"{path}\" declaring flag \"{flag}\"")]
fn declare_flag(context: &VocabularyPolicyContext, #[step_args] declared: PathAndFlag) {
    push_input(context, &declared.path, option(&declared.flag, &[]));
}

#[given("the command \"{path}\" declaring option \"{flag}\" without values")]
fn declare_path_option(context: &VocabularyPolicyContext, #[step_args] declared: PathAndFlag) {
    push_input(context, &declared.path, path_option(&declared.flag));
}

#[given("the agent context declares a \"{kind}\" exception for \"{name}\" scoped to \"{scope}\"")]
fn declare_exception(context: &VocabularyPolicyContext, #[step_args] declared: ScopedException) {
    let mut exceptions = context.exceptions.get_or_insert_with(Vec::new);
    exceptions.push(PolicyException {
        kind: declared.kind,
        name: declared.name,
        command_path: Some(declared.scope),
    });
}

#[when("the vocabulary rules check the command surface in \"{mode}\" mode")]
fn check_in_mode(context: &VocabularyPolicyContext, mode: String) -> StepResult<()> {
    let enforcement = policy_mode(&mode)?;
    let mut policy_context = AgentContext::new("vocabulary-scenario");
    if let Some(commands) = context.commands.with_ref(Clone::clone) {
        policy_context.commands = commands;
    }
    if let Some(exceptions) = context.exceptions.with_ref(Clone::clone) {
        policy_context.policy.exceptions = exceptions;
    }
    context.report.set(check_vocabulary(
        &policy_context,
        enforcement,
        &PolicyInputs::default(),
    ));
    Ok(())
}

#[then("every finding has severity \"{severity}\"")]
fn every_finding_has_severity(
    context: &VocabularyPolicyContext,
    severity: String,
) -> StepResult<()> {
    let expected = severity_named(&severity)?;
    let report = report(context)?;
    if report.results.is_empty() {
        return Err("the scenario must produce at least one finding to assert a severity".into());
    }
    for finding in &report.results {
        if finding.severity != expected {
            return Err(format!("every finding must carry `{severity}`, got {finding:?}").into());
        }
    }
    Ok(())
}

#[then("the replacements are \"{first}\", \"{second}\", \"{third}\", and \"{fourth}\"")]
fn replacements_are(
    context: &VocabularyPolicyContext,
    #[step_args] names: Replacements,
) -> StepResult<()> {
    let mut actual = replacements(context)?;
    actual.sort();
    let mut expected = vec![names.first, names.second, names.third, names.fourth];
    expected.sort();
    if actual != expected {
        return Err(format!(
            "the replacement set must match the feature: expected {expected:?}, got {actual:?}"
        )
        .into());
    }
    Ok(())
}

#[then("the report summary counts {count:usize} deny findings")]
fn summary_counts_deny(context: &VocabularyPolicyContext, count: usize) -> StepResult<()> {
    let report = report(context)?;
    if report.summary.deny != count {
        return Err(format!(
            "the summary must count {count} deny findings, got {}",
            report.summary.deny
        )
        .into());
    }
    if report.summary.total != report.results.len() {
        return Err(format!(
            "the summary total must equal the number of results: {} against {}",
            report.summary.total,
            report.results.len()
        )
        .into());
    }
    Ok(())
}

#[then(
    "the report has a \"{severity}\" finding \"{code}\" for \"{path}\" replaced by \"{replacement}\""
)]
fn report_has_finding(
    context: &VocabularyPolicyContext,
    #[step_args] row: FindingRow,
) -> StepResult<()> {
    let expected_severity = severity_named(&row.severity)?;
    let report = report(context)?;
    let matching = report.results.iter().find(|finding| {
        finding.code == row.code
            && path_of(&finding.message) == row.path
            && finding.replacement.as_deref() == Some(row.replacement.as_str())
    });
    let Some(finding) = matching else {
        return Err(format!(
            "expected a {} finding `{}` for `{}` replaced by `{}`, got {:#?}",
            row.severity, row.code, row.path, row.replacement, report.results
        )
        .into());
    };
    if finding.severity != expected_severity {
        return Err(format!(
            "the finding must carry the severity the scenario names, got {:?}",
            finding.severity
        )
        .into());
    }
    Ok(())
}

#[then("the report has no finding for \"{path}\"")]
fn report_has_no_finding_for(context: &VocabularyPolicyContext, path: String) -> StepResult<()> {
    let report = report(context)?;
    let matching = report
        .results
        .iter()
        .filter(|finding| path_of(&finding.message) == path)
        .collect::<Vec<_>>();
    if !matching.is_empty() {
        return Err(format!("`{path}` must have no finding, got {matching:#?}").into());
    }
    Ok(())
}

#[then("the report has no findings")]
fn report_has_no_findings(context: &VocabularyPolicyContext) -> StepResult<()> {
    let report = report(context)?;
    if !report.results.is_empty() {
        return Err(format!("the report must be empty, got {:#?}", report.results).into());
    }
    Ok(())
}

/// Declares the command with the supplied path when the scenario has not.
fn ensure_command(context: &VocabularyPolicyContext, path: &str) {
    let wanted = segments(path);
    let mut commands = context.commands.get_or_insert_with(Vec::new);
    if !commands.iter().any(|command| command.path == wanted) {
        commands.push(build_command(path));
    }
}

/// Appends one input to the command with the supplied path, declaring it first
/// when the scenario named no command surface.
fn push_input(context: &VocabularyPolicyContext, path: &str, input: ortho_config::AgentInput) {
    let wanted = segments(path);
    let mut commands = context.commands.get_or_insert_with(Vec::new);
    if let Some(command) = commands.iter_mut().find(|command| command.path == wanted) {
        command.inputs.push(input);
    } else {
        let mut command = build_command(path);
        command.inputs.push(input);
        commands.push(command);
    }
}

/// Returns the report the `When` step produced.
fn report(context: &VocabularyPolicyContext) -> StepResult<PolicyReport> {
    context
        .report
        .with_ref(Clone::clone)
        .ok_or_else(|| "the vocabulary rules must be run before the outcome is read".into())
}

/// Returns the replacements the report names, in report order.
///
/// A finding without a replacement is an error rather than a skipped row: the
/// contract is that every vocabulary finding names one, so silently dropping
/// `None` would let a report that violates it satisfy the replacement set.
fn replacements(context: &VocabularyPolicyContext) -> StepResult<Vec<String>> {
    let report = report(context)?;
    report
        .results
        .iter()
        .map(|finding| {
            finding.replacement.clone().ok_or_else(|| {
                format!("every vocabulary finding must name a replacement, got {finding:?}").into()
            })
        })
        .collect()
}

/// Returns the command path a message names, or the empty string.
///
/// Every vocabulary message opens with the word `command` followed by the path
/// in backticks, so the first backtick-delimited field is that path.
fn path_of(message: &str) -> String {
    message.split('`').nth(1).unwrap_or_default().to_owned()
}

/// Maps a feature-file mode name onto the enforcement mode.
fn policy_mode(name: &str) -> StepResult<PolicyMode> {
    match name {
        "off" => Ok(PolicyMode::Off),
        "warn" => Ok(PolicyMode::Warn),
        "deny" => Ok(PolicyMode::Deny),
        other => Err(format!("`{other}` is not an enforcement mode").into()),
    }
}

/// Maps a feature-file severity name onto the report severity.
fn severity_named(name: &str) -> StepResult<PolicySeverity> {
    match name {
        "off" => Ok(PolicySeverity::Off),
        "warn" => Ok(PolicySeverity::Warn),
        "deny" => Ok(PolicySeverity::Deny),
        other => Err(format!("`{other}` is not a policy severity").into()),
    }
}
