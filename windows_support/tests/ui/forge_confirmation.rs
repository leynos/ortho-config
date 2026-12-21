//! Attempt to fabricate a successful teardown without supervising a job.
fn main() {
    let _ = ortho_config_windows_support::TreeTermination { active_processes: 0 };
}
