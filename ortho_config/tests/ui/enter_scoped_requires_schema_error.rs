//! `enter_scoped` requires its closure to return the schema error type.
//!
//! A handwritten collector that returns a different error type must not
//! compile, because `enter_scoped` restores the stack on the schema error path.

use ortho_config::RequiredSchemaStack;

fn main() {
    let mut stack = RequiredSchemaStack::new();
    let _ = stack.enter_scoped::<u8, _>(|_active| Ok::<(), ()>(()));
}
