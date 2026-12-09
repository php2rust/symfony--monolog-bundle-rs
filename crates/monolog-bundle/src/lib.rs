//! Port of symfony/monolog-bundle: the `monolog` configuration tree,
//! extension and compiler passes ([`dependency_injection`]), the service
//! file ([`config`]), and [`register_classes`], what PHP's autoloader
//! knows of this package's classes, for a container's class registry.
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

use symfony_dependency_injection::class_metadata::{ClassMetadata, ClassRegistry};

use crate::dependency_injection::configuration;

/// `Symfony\Component\Config\Definition\ConfigurationInterface`.
const CONFIGURATION_INTERFACE: &str =
    "Symfony\\Component\\Config\\Definition\\ConfigurationInterface";

/// Adds this package's classes that the container asks about to `registry`.
///
/// That is the `Configuration` that `Extension::getConfiguration()` looks
/// for next to `MonologExtension`. A class the registry already has (a
/// recording of PHP's) is kept.
pub fn register_classes(registry: &mut ClassRegistry) {
    if registry.class(CONFIGURATION_INTERFACE).is_none() {
        registry.add_class(ClassMetadata::interface(CONFIGURATION_INTERFACE));
    }
    if registry.class(configuration::CLASS).is_none() {
        registry.add_class(
            ClassMetadata::class(configuration::CLASS).with_interfaces(&[CONFIGURATION_INTERFACE]),
        );
    }
}
