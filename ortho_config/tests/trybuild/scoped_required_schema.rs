//! Trybuild fixture for `RequiredSchemaStack::enter_scoped` and the generated
//! schema dependency boundary.
//!
//! A downstream crate declares only `ortho_config` and `serde`, never
//! `scopeguard`, yet it must compile the derive's generated `enter_scoped`
//! call and its own handwritten scoped collector. A change that leaked
//! `scopeguard` into generated output, or that altered the public
//! `enter_scoped` signature, would fail to compile this fixture.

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
