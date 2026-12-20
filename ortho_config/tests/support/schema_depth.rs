//! Compose real generated schemas after a chain of distinct handwritten types.

use super::{Database, NestedRoot};
use anyhow::{Result, ensure};
use ortho_config::{RequiredConfigSchema, RequiredSchemaError, RequiredSchemaStack, SchemaField};
use std::marker::PhantomData;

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

#[test]
fn generated_child_exceeds_the_limit_but_a_leaf_fits() -> Result<()> {
    let mut stack = RequiredSchemaStack::new();
    let error = BeforeRoot::<NestedRoot>::collect_required_schema(&mut stack)
        .expect_err("the generated Database child would be entry 65");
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
