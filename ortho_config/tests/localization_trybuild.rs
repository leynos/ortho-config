//! Trybuild coverage for the compile-time localization public paths.

/// Locks the public localization and locale-resolution paths for downstream
/// implementors.
///
/// Each pass fixture must compile against its documented re-exports; the
/// compile-fail fixtures pin the duplicate-id diagnostic and the boot-handle
/// typestate so a loosened validation rule or a cloneable handle cannot pass
/// silently.
#[test]
fn localization_public_paths_compile() {
    let t = trybuild::TestCases::new();
    t.pass("tests/trybuild/localization_public_paths.rs");
    t.pass("tests/trybuild/locale_resolver_public_paths.rs");
    t.pass("tests/trybuild/boot_localizer_public_paths.rs");
    t.compile_fail("tests/ui/localization_id_collision.rs");
    t.compile_fail("tests/ui/boot_handle_clone.rs");
    t.compile_fail("tests/ui/boot_handle_repeated_finalize.rs");
    t.compile_fail("tests/ui/boot_handle_use_after_terminal.rs");
    t.compile_fail("tests/ui/boot_snapshot_complete_terminal.rs");
}
