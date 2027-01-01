//! Compose real generated schemas after a chain of distinct handwritten types.
//!
//! These cases prove the generated composition path shares the depth ceiling:
//! a generated child is refused at entry 65 with an ordered payload, a
//! generated leaf is accepted at entry 64 on the same stack, a generated
//! flatten is measured at the boundary without double-counting, and the loader
//! maps the refusal to a validation error under the schema key.

use super::{Database, NestedRoot};
use anyhow::{Result, ensure};
use ortho_config::{
    MAX_REQUIRED_SCHEMA_DEPTH, OrthoConfig, OrthoError, RequiredConfigSchema, RequiredSchemaError,
    RequiredSchemaStack, SchemaField,
};
use serde::{Deserialize, Serialize};
use std::any::type_name;
use std::marker::PhantomData;

#[derive(Debug, Deserialize, Serialize)]
struct Layer<T>(PhantomData<T>);

impl<T: RequiredConfigSchema> RequiredConfigSchema for Layer<T> {
    fn collect_required_schema(
        stack: &mut RequiredSchemaStack,
    ) -> Result<Vec<SchemaField>, RequiredSchemaError> {
        stack.enter_scoped::<Self, _>(T::collect_required_schema)
    }
}

// Each alias doubles the number of distinct active types.
type Two<T> = Layer<Layer<T>>;
type Four<T> = Two<Two<T>>;
type Eight<T> = Four<Four<T>>;
type Sixteen<T> = Eight<Eight<T>>;
type ThirtyTwo<T> = Sixteen<Sixteen<T>>;
type BeforeRoot<T> = ThirtyTwo<Sixteen<Eight<Four<Two<Layer<T>>>>>>;
type BeforeFlatten<T> = ThirtyTwo<Sixteen<Eight<Four<Two<T>>>>>;

/// Expected active-type names for a test composition, outermost first.
///
/// Deriving the expectation from the type structure checks that admission
/// records every wrapper in nesting order, without hard-coding 64 names.
trait ActiveNames {
    /// Names from the outermost active type to the innermost one.
    fn active_names() -> Vec<&'static str>;
}

impl ActiveNames for Database {
    fn active_names() -> Vec<&'static str> {
        vec![type_name::<Self>()]
    }
}

impl ActiveNames for NestedRoot {
    fn active_names() -> Vec<&'static str> {
        vec![type_name::<Self>()]
    }
}

impl<T: ActiveNames> ActiveNames for Layer<T> {
    fn active_names() -> Vec<&'static str> {
        let mut names = vec![type_name::<Self>()];
        names.extend(T::active_names());
        names
    }
}

/// A generated root whose child composes by flattening, not by a wrapper key.
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "MDF_")]
struct FlattenedRoot {
    /// The generated object composes at this level.
    #[serde(flatten)]
    #[ortho_config(nested, skip_cli)]
    database: Database,
}

impl ActiveNames for FlattenedRoot {
    fn active_names() -> Vec<&'static str> {
        vec![type_name::<Self>()]
    }
}

/// A generated loader whose child makes composition one level too deep.
///
/// The root occupies one slot, the 63 handwritten layers fill the remaining
/// 63, and the generated leaf would be entry 65.
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "MDL_")]
struct DeepLoaderRoot {
    /// The deep child that crosses the ceiling during the loader's walk.
    #[ortho_config(nested, skip_cli)]
    child: BeforeRoot<Database>,
}

/// Assert the structured depth refusal and the ordered chain it carries.
///
/// `Composed` names the outermost composed type; its expected active
/// ancestors are compared in order, followed by the refused type.
fn assert_depth_refusal<Composed: ActiveNames>(
    error: &RequiredSchemaError,
    expected_refused: &'static str,
) -> Result<()> {
    let RequiredSchemaError::DepthExceeded { limit, chain } = error else {
        anyhow::bail!("expected DepthExceeded, got {error:?}");
    };
    ensure!(
        *limit == MAX_REQUIRED_SCHEMA_DEPTH,
        "the error must name the fixed limit, got {limit}"
    );
    ensure!(
        chain.len() == MAX_REQUIRED_SCHEMA_DEPTH + 1,
        "the chain must hold 64 active types and the refused type, got {}",
        chain.len()
    );
    let mut expected = Composed::active_names();
    expected.push(expected_refused);
    ensure!(
        chain.as_slice() == expected.as_slice(),
        "the chain must list the ancestors outermost first, expected {expected:?}, got {chain:?}"
    );
    Ok(())
}

#[test]
fn generated_child_exceeds_the_limit_but_a_leaf_fits() -> Result<()> {
    let mut stack = RequiredSchemaStack::new();
    let error = BeforeRoot::<NestedRoot>::collect_required_schema(&mut stack)
        .expect_err("the generated Database child would be entry 65");
    assert_depth_refusal::<BeforeRoot<NestedRoot>>(&error, type_name::<Database>())?;
    ensure!(error.to_string().contains("64"), "missing limit in {error}");
    ensure!(stack.chain().is_empty(), "rejection leaked an ancestor");
    let fields = BeforeRoot::<Database>::collect_required_schema(&mut stack)?;
    ensure!(
        !fields.is_empty(),
        "the generated leaf at depth 64 must run"
    );
    ensure!(stack.chain().is_empty(), "success leaked an ancestor");
    Ok(())
}

#[test]
fn generated_flatten_at_64_fits_and_65_is_refused() -> Result<()> {
    let mut stack = RequiredSchemaStack::new();
    // FlattenedRoot is entry 63 and its flattened child Database is entry 64;
    // the wrapper key is not a type, so the flatten adds no level.
    let fields = BeforeFlatten::<FlattenedRoot>::collect_required_schema(&mut stack)?;
    ensure!(
        fields.iter().any(|field| field.key == "host"),
        "the flattened child at 64 must compose its leaves, got {fields:?}"
    );
    ensure!(stack.chain().is_empty(), "success leaked an ancestor");

    let error = BeforeRoot::<FlattenedRoot>::collect_required_schema(&mut stack)
        .expect_err("the flattened Database child would be entry 65");
    assert_depth_refusal::<BeforeRoot<FlattenedRoot>>(&error, type_name::<Database>())?;
    ensure!(stack.chain().is_empty(), "refusal leaked an ancestor");
    Ok(())
}

#[test]
fn loader_maps_depth_exceeded_to_validation_with_schema_key() -> Result<()> {
    let error = DeepLoaderRoot::load_from_iter(["loader-root"])
        .expect_err("the generated loader must refuse the over-deep schema");
    let OrthoError::Validation { key, message } = error.as_ref() else {
        anyhow::bail!("expected OrthoError::Validation, got {error:?}");
    };
    ensure!(
        key == "required_values_schema",
        "unexpected validation key {key}"
    );
    ensure!(
        message.contains("exceeds depth 64") && message.contains(type_name::<Database>()),
        "the message must name the limit and the refused type, got {message}"
    );
    Ok(())
}
