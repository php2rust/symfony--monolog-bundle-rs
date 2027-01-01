//! The integration tests, built as one binary. Each `tests/*.rs` file is a
//! module.
//!
//! Upstream: none

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::used_underscore_binding,
    non_snake_case,
    reason = "test code: PHPUnit's test names, a panic is a test failure, and rstest \
              fixtures that only set state are `_` parameters"
)]

mod add_processors_pass_test;
mod bridge_recorded;
mod common;
mod configuration_recorded;
mod configuration_test;
mod dependency_injection_test_case;
mod dump;
mod extension_recorded;
mod formatter_configurator_test;
mod logger_channel_pass_test;
mod monolog_bundle_test;
mod monolog_extension_test;
mod run_time_recorded;
mod service_files_recorded;
mod yaml_monolog_extension_test;
