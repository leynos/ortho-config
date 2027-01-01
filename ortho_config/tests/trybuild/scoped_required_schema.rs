//! Trybuild fixture for `RequiredSchemaStack::enter_scoped` and the derive's
//! generated scoped entry.
//!
//! The fixture source names only `ortho_config` and `serde`, and it compiles
//! both the derive's generated `enter_scoped` call and a handwritten scoped
//! collector. It pins the public `enter_scoped` signature and the runtime path
//! the generated code resolves.
//!
//! Trybuild copies the parent package's dependencies, including `scopeguard`,
//! into the scratch manifest, so this fixture alone does not prove dependency
//! isolation. That boundary is evidenced by the generated-token assertion in
//! `ortho_config_macros/src/derive/generate/required_schema/tests.rs` and by
//! the fresh-consumer canary workflow.

use ortho_config::{RequiredConfigSchema, RequiredSchemaError, RequiredSchemaStack};
use serde::{Deserialize, Serialize};

/// A leaf child whose schema the derive emits through `enter_scoped`.
#[derive(Debug, Deserialize, Serialize, RequiredConfigSchema)]
struct Child {
    /// The child's single required key.
    host: String,
}

/// A handwritten collector that composes the derived child through the
/// runtime's scoped entry.
struct Custom;

impl RequiredConfigSchema for Custom {
    fn collect_required_schema(
        stack: &mut RequiredSchemaStack,
    ) -> Result<Vec<ortho_config::SchemaField>, RequiredSchemaError> {
        stack.enter_scoped::<Self, _>(|active| Child::collect_required_schema(active))
    }
}

fn main() {
    let mut stack = RequiredSchemaStack::new();
    let child = Child::collect_required_schema(&mut stack);
    let custom = Custom::collect_required_schema(&mut stack);
    let _both = (child, custom);
}
