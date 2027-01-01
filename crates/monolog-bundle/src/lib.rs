//! Port of symfony/monolog-bundle: the `monolog` configuration tree,
//! extension and compiler passes ([`dependency_injection`]), the service
//! file ([`config`]), the bundle ([`MonologBundle`]), the run-time
//! [`HandlerLifecycleManager`] and
//! [`dependency_injection::FormatterConfigurator`], and
//! [`register_classes`], what PHP's autoloader knows of this package's
//! classes, for a container's class registry.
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
mod handler_lifecycle_manager;
mod monolog_bundle;
mod object;
mod php;
pub mod services;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_dependency_injection::class_metadata::{ClassMetadata, ClassRegistry};

use crate::dependency_injection::{FormatterConfigurator, configuration, formatter_configurator};
pub use crate::handler_lifecycle_manager::{HANDLER_LIFECYCLE_MANAGER, HandlerLifecycleManager};
pub use crate::monolog_bundle::MonologBundle;

/// `Symfony\Component\Config\Definition\ConfigurationInterface`.
const CONFIGURATION_INTERFACE: &str =
    "Symfony\\Component\\Config\\Definition\\ConfigurationInterface";

/// Adds this package's classes that the container asks about to `registry`.
///
/// They are the `Configuration` that `Extension::getConfiguration()`
/// looks for next to `MonologExtension`, and the run-time classes the
/// service definitions name, with their constructors:
/// `HandlerLifecycleManager`, `FormatterConfigurator` and the classes of
/// Monolog ([`services`]). A class the
/// registry already has (a recording of PHP's) keeps its metadata and
/// gains the constructor.
pub fn register_classes(registry: &mut ClassRegistry) {
    if registry.class(CONFIGURATION_INTERFACE).is_none() {
        registry.add_class(ClassMetadata::interface(CONFIGURATION_INTERFACE));
    }
    if registry.class(configuration::CLASS).is_none() {
        registry.add_class(
            ClassMetadata::class(configuration::CLASS).with_interfaces(&[CONFIGURATION_INTERFACE]),
        );
    }

    let manager = class_or(
        registry,
        HANDLER_LIFECYCLE_MANAGER,
        "vendor://symfony/monolog-bundle/src/HandlerLifecycleManager.php",
    )
    .with_constructor(|arguments| {
        Ok(Value::new_object(HandlerLifecycleManager::new(
            argument(arguments, 0, "handlers").unwrap_or_default(),
        )))
    });
    registry.add_class(manager);

    let configurator = class_or(
        registry,
        formatter_configurator::CLASS,
        "vendor://symfony/monolog-bundle/src/DependencyInjection/FormatterConfigurator.php",
    )
    .with_constructor(|arguments| {
        let include_stacktraces =
            argument(arguments, 0, "includeStacktraces").is_some_and(|v| v.is_truthy());
        let base_path = argument(arguments, 1, "basePath")
            .filter(|v| !v.is_null())
            .and_then(|v| v.to_php_string_or_stringable())
            .map(|s| s.to_string_lossy().into_owned());
        Ok(Value::new_object(FormatterConfigurator::new(
            include_stacktraces,
            base_path,
        )))
    });
    registry.add_class(configurator);
    services::register_classes(registry);
}

/// The registry's metadata of `class`, or a new class declared in `file`.
fn class_or(registry: &ClassRegistry, class: &str, file: &str) -> ClassMetadata {
    registry.class(class).map_or_else(
        || ClassMetadata::class(class).with_file(file),
        |c| (*c).clone(),
    )
}

/// A constructor argument, by position or name.
fn argument(arguments: &PhpArray, position: i64, name: &str) -> Option<Value> {
    arguments
        .get(&Key::Int(position))
        .or_else(|| arguments.get(&Key::from(name)))
        .cloned()
}
