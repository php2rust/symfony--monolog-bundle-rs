//! Port of Symfony\Bundle\MonologBundle\DependencyInjection: the
//! `monolog` configuration tree and the compiler passes.
//!
//! Upstream: none

pub mod compiler;
pub mod configuration;

pub use configuration::Configuration;
