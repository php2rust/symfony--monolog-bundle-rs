//! `MonologBundle` and `HandlerLifecycleManager`, which have no upstream
//! tests: the passes `build()` adds, and `shutdown()` closing the handlers
//! the container already made, and only those (the manager's iterator
//! holds references that ignore uninitialized services, as upstream's
//! `MonologExtensionTest` checks).
//!
//! The handlers are objects of a test class whose `close()` records its
//! name.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the container, its class registry and the closed-handler log are shared as Arcs"
)]

use std::sync::{Arc, Mutex};

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_rustfony_monolog_bundle::dependency_injection::MonologExtension;
use php2rs_rustfony_monolog_bundle::{HandlerLifecycleManager, MonologBundle};
use symfony_dependency_injection::class_metadata::ClassMetadata;
use symfony_dependency_injection::compiler::Pass;
use symfony_dependency_injection::container::Container;
use symfony_dependency_injection::container_interface::ContainerInterface;
use symfony_dependency_injection::extension::ExtensionInterface;
use symfony_dependency_injection::kernel::BundleInterface;
use symfony_dependency_injection::service_object::{self, ServiceObject};
use symfony_dependency_injection::{ContainerBuilder, Definition, InvalidBehavior};

use crate::extension_recorded::{CLASSES, installed};

const CLOSABLE_HANDLER: &str = "Test\\ClosableHandler";

type Closed = Arc<Mutex<Vec<String>>>;

/// A handler object named `name` whose `close()` adds the name to
/// `closed`.
fn handler(name: &str, closed: &Closed) -> Value {
    let closed = closed.clone();
    let name = name.to_owned();
    ServiceObject::new(CLOSABLE_HANDLER)
        .implements("Monolog\\Handler\\HandlerInterface")
        .method("close", move |_, _| {
            closed.lock().unwrap().push(name.clone());
            Ok(Value::Null)
        })
        .into_value()
}

#[test]
fn build_adds_the_three_passes() {
    let mut container = ContainerBuilder::new();
    let before = container
        .get_compiler_pass_config()
        .get_before_optimization_passes()
        .len();

    MonologBundle::new().build(&mut container).unwrap();

    let passes: Vec<String> = container
        .get_compiler_pass_config()
        .get_before_optimization_passes()
        .iter()
        .map(Pass::class)
        .collect();
    assert_eq!(before + 3, passes.len());
    let position = |class: &str| passes.iter().position(|p| p == class);
    let monolog: Vec<Option<usize>> = [
        "Symfony\\Bundle\\MonologBundle\\DependencyInjection\\Compiler\\LoggerChannelPass",
        "Symfony\\Bundle\\MonologBundle\\DependencyInjection\\Compiler\\AddProcessorsPass",
        "Symfony\\Bundle\\MonologBundle\\DependencyInjection\\Compiler\\AddHandlersToManagerPass",
    ]
    .into_iter()
    .map(position)
    .collect();
    assert!(
        monolog.iter().all(Option::is_some) && monolog.is_sorted(),
        "{passes:?}"
    );
}

#[test]
fn the_bundle_extension_is_monolog_extension() {
    let extension = MonologBundle::new()
        .get_container_extension()
        .unwrap()
        .expect("an extension");
    assert_eq!("monolog", extension.get_alias());
    assert_eq!(
        "Symfony\\Bundle\\MonologBundle\\DependencyInjection\\MonologExtension",
        extension.class()
    );
}

#[test]
fn shutdown_closes_the_handlers_of_the_lifecycle_manager() {
    let closed = Closed::default();
    let container = Container::new(None);
    let manager = HandlerLifecycleManager::new(Value::Array(php_array![
        handler("main", &closed),
        handler("other", &closed),
    ]));
    container
        .set(
            "monolog.handler_lifecycle_manager",
            Some(Value::new_object(manager)),
        )
        .unwrap();
    let bundle = MonologBundle::new();
    let container: Arc<dyn ContainerInterface> = container;
    bundle.set_container(Some(container));

    bundle.shutdown().unwrap();

    assert_eq!(vec!["main", "other"], *closed.lock().unwrap());
}

#[test]
fn shutdown_without_a_container_or_a_manager_does_nothing() {
    let bundle = MonologBundle::new();
    bundle.shutdown().unwrap();

    let container: Arc<dyn ContainerInterface> = Container::new(None);
    bundle.set_container(Some(container));
    bundle.shutdown().unwrap();
}

#[test]
fn the_manager_closes_only_the_handlers_already_made() {
    installed();
    let closed = Closed::default();
    let mut classes = (**CLASSES).clone();
    let log = closed.clone();
    classes.add_class(
        ClassMetadata::class(CLOSABLE_HANDLER).with_constructor(move |arguments| {
            let name = arguments
                .values()
                .next()
                .and_then(Value::to_php_string)
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
            Ok(handler(&name, &log))
        }),
    );
    let mut container = ContainerBuilder::new();
    container.set_class_registry(Arc::new(classes));
    MonologBundle::new().build(&mut container).unwrap();
    MonologExtension::new()
        .load(&[Value::Array(PhpArray::new())], &mut container)
        .unwrap();
    for name in ["made", "unused"] {
        let definition = Definition::new(Some(CLOSABLE_HANDLER), php_array![name]);
        definition.set_public(true);
        definition.add_tag("monolog.handler", PhpArray::new());
        container
            .set_definition(&format!("handler.{name}"), definition)
            .unwrap();
    }
    container.compile(false).unwrap();
    let shared = Arc::new(Mutex::new(container));
    let mut builder = shared.lock().unwrap();
    builder.set_shared(Arc::downgrade(&shared));
    builder
        .get("handler.made", InvalidBehavior::Exception)
        .unwrap();
    let manager = builder
        .get(
            "monolog.handler_lifecycle_manager",
            InvalidBehavior::Exception,
        )
        .unwrap()
        .expect("the manager");
    drop(builder);

    service_object::call_method(&manager, "close", &[]).unwrap();

    assert_eq!(vec!["made"], *closed.lock().unwrap());
}
