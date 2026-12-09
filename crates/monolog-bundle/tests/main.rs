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

mod configuration_recorded;
mod configuration_test;
mod dump;
mod service_files_recorded;
