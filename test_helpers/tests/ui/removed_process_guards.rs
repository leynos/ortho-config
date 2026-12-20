//! The test helper crate must expose no process-wide mutation guards.
use ortho_config_test_helpers::{cwd, env};

fn main() {
    let _: Option<cwd::CwdGuard> = None;
    let _: Option<env::EnvVarGuard> = None;
}
