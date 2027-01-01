//! Monolog's classes as services of a container: loggers, handlers,
//! formatters and processors with their constructors, and the methods
//! that the service definitions of this bundle call.
//!
//! The classes that need a client or a service of another package (Gelf,
//! Elasticsearch, Redis, mail, Slack and others) are not here, and of
//! symfony/monolog-bridge only the handlers of the console and of the log
//! server, the formatter of the console and the strategy for HTTP status
//! codes are. An application gives such a service, or its own, with [`handler_value`], [`formatter_value`] and
//! [`processor_value`].
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the objects of a container are shared (Arc)"
)]

mod arguments;
mod bridge;
mod formatters;
mod handlers;
mod processors;

use std::iter;
use std::result::Result as StdResult;
use std::sync::{Arc, PoisonError};

use monolog::Logger;
use php2rs_compatibility_tools::value::value::Thrown;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_dependency_injection::bundle_support::service::{add_class, add_interfaces};
use symfony_dependency_injection::class_metadata::{ClassMetadata, ClassRegistry, MethodMetadata};
use symfony_dependency_injection::exception::Result;
use symfony_dependency_injection::logger_object::{LoggerObject, logger_source_of};

pub use self::formatters::{FORMATTER_INTERFACE, formatter_of, formatter_value};
pub use self::handlers::{HANDLER_INTERFACE, handler_of, handler_value, strategy_value};
pub use self::processors::{PROCESSOR_INTERFACE, processor_of, processor_value};

/// `Monolog\Logger`.
pub const LOGGER: &str = "Monolog\\Logger";
const RESETTABLE_INTERFACE: &str = "Monolog\\ResettableInterface";

/// The constructor of a class of the container.
type Constructor = Box<dyn Fn(&PhpArray) -> Result<Value> + Send + Sync>;

/// Gives Monolog's classes their constructors in `registry`.
pub(crate) fn register_classes(registry: &mut ClassRegistry) {
    let logger: Constructor = Box::new(new_logger);
    let classes = iter::once((LOGGER, logger))
        .chain(handlers::classes())
        .chain(formatters::classes())
        .chain(processors::classes())
        .chain(bridge::classes());
    for (class, constructor) in classes {
        if registry.class(class).is_none() {
            add_unknown_class(registry, class);
        }
        add_class(registry, class, &[], constructor);
    }
    bridge::declare_listeners(registry);
}

/// Adds `class` with what the bundle asks of it: its interfaces, and
/// `pushProcessor()` of the classes that have it.
fn add_unknown_class(registry: &mut ClassRegistry, class: &str) {
    let interfaces = interfaces(class);
    add_interfaces(registry, interfaces);
    let path = class.replace('\\', "/");
    let file = class
        .strip_prefix("Symfony\\Bridge\\Monolog\\")
        .map_or_else(
            || format!("monolog/monolog/src/{path}.php"),
            |class| format!("symfony/monolog-bridge/{}.php", class.replace('\\', "/")),
        );
    let mut metadata = ClassMetadata::class(class)
        .with_file(&format!("vendor://{file}"))
        .with_interfaces(interfaces);
    if class == LOGGER || interfaces.contains(&handlers::PROCESSABLE_INTERFACE) {
        metadata = metadata.with_method(MethodMetadata::public("pushProcessor"));
    }
    registry.add_class(metadata);
}

/// The interfaces of a class of Monolog.
fn interfaces(class: &str) -> &'static [&'static str] {
    match class {
        LOGGER => &["Psr\\Log\\LoggerInterface", RESETTABLE_INTERFACE],
        "Monolog\\Handler\\NullHandler" | "Monolog\\Handler\\NoopHandler" => &[HANDLER_INTERFACE],
        "Monolog\\Processor\\UidProcessor" => &[PROCESSOR_INTERFACE, RESETTABLE_INTERFACE],
        _ if class.starts_with("Monolog\\Processor\\") => &[PROCESSOR_INTERFACE],
        _ if class.contains("Monolog\\Formatter\\") => &[FORMATTER_INTERFACE],
        _ if class.contains("Monolog\\Handler\\FingersCrossed\\") => {
            &[handlers::STRATEGY_INTERFACE]
        }
        _ => &[
            HANDLER_INTERFACE,
            handlers::PROCESSABLE_INTERFACE,
            RESETTABLE_INTERFACE,
        ],
    }
}

/// `$logger->push...($value)`.
type Push = fn(&Logger, &Value) -> StdResult<(), Thrown>;

/// `new Logger($name, $handlers, $processors)`.
fn new_logger(arguments: &PhpArray) -> Result<Value> {
    let arguments = arguments::Arguments::new(LOGGER, arguments);
    let logger = Logger::new(arguments.required_string(0, "name")?);
    // The first one of a list is called first: it is pushed last.
    let pushes: [(PhpArray, Push); 2] = [
        (arguments.array(1, "handlers"), push_handler),
        (arguments.array(2, "processors"), push_processor),
    ];
    for (values, push) in pushes {
        let values = values.values().cloned().collect::<Vec<_>>();
        for value in values.iter().rev() {
            push(&logger, value).map_err(|error| arguments::thrown(&error))?;
        }
    }
    Ok(logger_value(Arc::new(logger)))
}

/// `logger` as a service.
pub fn logger_value(logger: Arc<Logger>) -> Value {
    let own = Arc::clone(&logger);
    let source = Arc::clone(&logger);
    LoggerObject::new(LOGGER, logger)
        .with_interfaces(&[RESETTABLE_INTERFACE])
        .with_methods(
            &[
                "getName",
                "pushHandler",
                "pushProcessor",
                "useMicrosecondTimestamps",
                "useLoggingLoopDetection",
                "close",
                "reset",
            ],
            move |name, arguments| call(&own, name, arguments),
        )
        .with_source(source)
        .into_value()
}

/// The logger of a service.
pub fn logger_of(value: &Value) -> Option<Arc<Logger>> {
    logger_source_of(value)?.downcast().ok()
}

/// `$logger->$name(...$arguments)`.
fn call(logger: &Logger, name: &str, arguments: &[Value]) -> Option<StdResult<Value, Thrown>> {
    let first = arguments.first().unwrap_or(&Value::Null);
    let result = match name {
        "getName" => return Some(Ok(Value::from(logger.get_name()))),
        "pushHandler" => push_handler(logger, first),
        "pushProcessor" => push_processor(logger, first),
        "useMicrosecondTimestamps" => {
            logger.use_microsecond_timestamps(first.is_truthy());
            Ok(())
        }
        "useLoggingLoopDetection" => {
            logger.use_logging_loop_detection(first.is_truthy());
            Ok(())
        }
        "close" => logger.close(),
        "reset" => {
            logger.reset();
            Ok(())
        }
        _ => return None,
    };
    Some(result.map(|()| Value::Null))
}

fn push_handler(logger: &Logger, value: &Value) -> StdResult<(), Thrown> {
    let handler = handler_of(value)
        .ok_or_else(|| arguments::method_type_error(LOGGER, "pushHandler", HANDLER_INTERFACE))?;
    logger.push_handler(handler);
    Ok(())
}

fn push_processor(logger: &Logger, value: &Value) -> StdResult<(), Thrown> {
    let processor = processor_of(value).ok_or_else(|| {
        arguments::method_type_error(LOGGER, "pushProcessor", PROCESSOR_INTERFACE)
    })?;
    logger.push_processor(processor);
    Ok(())
}

/// Whether `class` is one of `classes`.
fn is_one_of(class: &str, classes: &[&str]) -> bool {
    let class = class.trim_start_matches('\\');
    classes
        .iter()
        .any(|known| known.eq_ignore_ascii_case(class))
}

/// PHP's `Error` for a method that the class does not have.
fn no_method(class: &str, method: &str) -> Thrown {
    Thrown::new(
        "Error",
        format!("Call to undefined method {class}::{method}()"),
        0,
    )
}

/// The guard of a poisoned lock: the data as the panic left it.
#[expect(
    clippy::disallowed_methods,
    reason = "a panic in another thread leaves the data usable, as PHP has no poisoning"
)]
fn ignore_poison<T>(error: PoisonError<T>) -> T {
    error.into_inner()
}
