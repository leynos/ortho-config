# Windows support for OrthoConfig

This crate provides the Windows adapter for OrthoConfig test helpers. Use the
process supervision API in `ortho_config_test_helpers` to run a child. The
adapter owns native handles and validates lease transfers.
