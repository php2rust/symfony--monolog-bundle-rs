//! Port of symfony/monolog-bundle. So far: the `monolog` configuration
//! tree ([`dependency_injection::Configuration`]).
//!
//! The bundle wires Monolog's classes into the container by name; the
//! configuration tree asks the monolog port for level names
//! (`Logger::toMonologLevel()`).
//!
//! Symfony source copyright (c) Fabien Potencier; distributed under MIT.
//!
//! Upstream: none

#![forbid(unsafe_code)]

pub mod config;
pub mod dependency_injection;
mod php;
