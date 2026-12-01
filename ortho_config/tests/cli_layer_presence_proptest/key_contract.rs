//! Generated-layer key contract for the sparse CLI layer.
//!
//! Reads the layer the generated compose body produced, so a drift between
//! the generated key model and the fixtures fails here.

use super::*;

/// The CLI layer appears exactly when some field was typed on the command line.
///
/// All sixteen combinations are enumerated rather than sampled, so the rule is
/// checked completely for four independently typed fields.
#[rstest]
fn cli_layer_presence_follows_typed_arguments(
    #[values(FixturePath::Declarative, FixturePath::Profiled)] path: FixturePath,
) -> Result<()> {
    for combination in 0_u8..(1 << FIELDS.len()) {
        run_generated_case(path, &TypedFields::from_mask(combination))
            .with_context(|| format!("typed-field mask {combination:#06b}"))?;
    }
    Ok(())
}

/// Compose one generated typed-field combination and assert membership, keys,
/// and values.
fn run_generated_case(path: FixturePath, typed: &TypedFields) -> Result<()> {
    let dir = tempfile::tempdir().context("create the fixture directory")?;
    let root = Utf8Path::from_path(dir.path())
        .ok_or_else(|| anyhow!("temporary fixture path is not UTF-8"))?
        .to_owned();
    let config_path = write_config(&root)?;
    let case = generated_case(typed);
    match path {
        FixturePath::Declarative => {
            let env = generated_environment::<DeclarativeDefaults>(&root, &config_path);
            compose_and_check::<DeclarativeDefaults, _>(&case, env)
        }
        FixturePath::Profiled => {
            let env = generated_environment::<ProfiledDefaults>(&root, &config_path);
            compose_and_check::<ProfiledDefaults, _>(&case, env)
        }
    }
}

/// The generated CLI layer's keys are exactly the typed fields' config keys.
///
/// This reads the layer the generated compose body produced, not a replica, so
/// it fails if the generated key model drifts from the fixture's.
#[rstest]
fn generated_cli_layer_keys_match_the_typed_fields(
    #[values(FixturePath::Declarative, FixturePath::Profiled)] path: FixturePath,
) -> Result<()> {
    match path {
        FixturePath::Declarative => check_layer_keys::<DeclarativeDefaults>(),
        FixturePath::Profiled => check_layer_keys::<ProfiledDefaults>(),
    }
}

/// Compose every typed-field combination and compare the CLI layer's keys.
fn check_layer_keys<T: CaseConfig>() -> Result<()> {
    for combination in 0_u8..(1 << FIELDS.len()) {
        let typed = TypedFields::from_mask(combination);
        let case = generated_case(&typed);
        let dir = tempfile::tempdir().context("create the fixture directory")?;
        let root = Utf8Path::from_path(dir.path())
            .ok_or_else(|| anyhow!("temporary fixture path is not UTF-8"))?
            .to_owned();
        let config_path = write_config(&root)?;
        let env = generated_environment::<T>(&root, &config_path);
        let composition = T::compose(case.arguments.iter().map(String::as_str), Arc::new(env));
        let (layers, errors) = composition.into_parts();
        ensure!(errors.is_empty(), "composition errors: {errors:?}");
        let mut present = layers
            .iter()
            .find(|layer| layer.provenance() == MergeProvenance::Cli)
            .and_then(|layer| layer.value().as_object())
            .map(|map| map.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        present.sort();
        let mut expected = expected_keys(&typed);
        expected.sort();
        ensure!(
            present == expected,
            "mask {combination:#06b}: expected layer keys {expected:?}, got {present:?}"
        );
    }
    Ok(())
}

/// The deserialization keys a typed-field set must put in the CLI layer.
fn expected_keys(typed: &TypedFields) -> Vec<String> {
    [
        (Field::Port, "listen_port"),
        (Field::Verbose, "verbose"),
        (Field::Label, "label"),
        (Field::Tags, "tags"),
    ]
    .into_iter()
    .filter(|(field, _)| typed.contains(*field))
    .map(|(_, key)| key.to_owned())
    .collect()
}
