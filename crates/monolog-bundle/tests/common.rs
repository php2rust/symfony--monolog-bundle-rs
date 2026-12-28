//! What several test files share: a container with `config/monolog.php`
//! loaded, as upstream's `PhpFileLoader` gives it, and the classes PHP's
//! autoloader finds for the tests.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the container's class registry and the loader's file locator are shared as Arcs"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::Value;
use php2rs_rustfony_monolog_bundle::config::{CONFIG_DIR, php_files};
use symfony_config::FileLocator;
use symfony_config::loader::LoaderInterface;
use symfony_dependency_injection::class_metadata::{
    ClassMetadata, ClassRegistry, MethodMetadata, ParameterMetadata,
};
use symfony_dependency_injection::loader::{PhpFileLoader, shared};
use symfony_dependency_injection::{ContainerBuilder, Definition, Reference};

pub const LOGGER_INTERFACE: &str = "Psr\\Log\\LoggerInterface";

/// A method with the given parameters, all typed `LoggerInterface`.
fn with_loggers(method: MethodMetadata, names: &[&str]) -> MethodMetadata {
    method.with_parameters(
        names
            .iter()
            .map(|n| ParameterMetadata::new(n, Some(LOGGER_INTERFACE)))
            .collect(),
    )
}

/// The classes the tests use: Monolog's logger and handlers (whether they
/// have `pushProcessor()`), the bridge's `ConsoleHandler`, and the test
/// files' own classes.
pub fn classes() -> Arc<ClassRegistry> {
    const NAMESPACE: &str = "Symfony\\Bundle\\MonologBundle\\Tests\\DependencyInjection\\Compiler";
    let mut registry = ClassRegistry::new();
    registry.add_class(ClassMetadata::interface(LOGGER_INTERFACE));
    registry.add_class(
        ClassMetadata::class("Monolog\\Logger")
            .with_interfaces(&[LOGGER_INTERFACE])
            .with_method(MethodMetadata::public("pushHandler"))
            .with_method(MethodMetadata::public("pushProcessor"))
            .with_method(MethodMetadata::public("useMicrosecondTimestamps")),
    );
    registry.add_class(ClassMetadata::class("Monolog\\Handler\\NullHandler"));
    registry.add_class(
        ClassMetadata::class("Symfony\\Bridge\\Monolog\\Handler\\ConsoleHandler")
            .with_method(MethodMetadata::public("pushProcessor")),
    );
    registry.add_class(ClassMetadata::class("stdClass"));
    registry.add_class(
        ClassMetadata::class(&format!("{NAMESPACE}\\DummyService")).with_method(with_loggers(
            MethodMetadata::public("__construct"),
            &["logger"],
        )),
    );
    registry.add_class(
        ClassMetadata::class(&format!("{NAMESPACE}\\DummyServiceWithTwoLoggers")).with_method(
            with_loggers(
                MethodMetadata::public("__construct"),
                &["logger", "otherLogger"],
            ),
        ),
    );
    registry.add_class(
        ClassMetadata::class(&format!("{NAMESPACE}\\DummyFactoryProduct")).with_method(
            with_loggers(MethodMetadata::public("__construct"), &["logger"]),
        ),
    );
    registry.add_class(
        ClassMetadata::class(&format!("{NAMESPACE}\\DummyFactory")).with_method(
            with_loggers(MethodMetadata::public("create"), &["other", "logger"])
                .with_static(true)
                .with_return_type(&format!("{NAMESPACE}\\DummyFactoryProduct")),
        ),
    );
    Arc::new(registry)
}

/// `$loader = new PhpFileLoader($container, new FileLocator(__DIR__.
/// '/../../../config')); $loader->load('monolog.php');`
pub fn load_monolog(container: ContainerBuilder) -> ContainerBuilder {
    let shared = shared(container);
    let dir = format!("vendor://{CONFIG_DIR}");
    let loader = PhpFileLoader::new(
        shared.clone(),
        Arc::new(FileLocator::new([dir.as_bytes()])),
        None,
        false,
    );
    for (path, php) in php_files() {
        loader.register(&path, php);
    }
    loader
        .load(&Value::from("monolog.php"), None)
        .expect("load");
    drop(loader);
    Arc::try_unwrap(shared)
        .unwrap_or_else(|_| panic!("the only reference"))
        .into_inner()
        .expect("the container lock")
}

/// A new container with the test classes and `monolog.php` loaded.
pub fn monolog_container() -> ContainerBuilder {
    let mut container = ContainerBuilder::new();
    container.set_class_registry(classes());
    load_monolog(container)
}

/// `(string) $value` of a reference argument.
pub fn reference_id(value: &Value) -> String {
    Reference::from_value(value)
        .map(|r| r.id().to_owned())
        .expect("a Reference")
}

/// `$container->getDefinition($id)`.
pub fn definition(container: &ContainerBuilder, id: &str) -> Definition {
    container.get_definition(id).expect(id)
}
