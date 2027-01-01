//! The classes of symfony/monolog-bridge as services: the console handler
//! with its formatter, the handler of the log server, and the activation
//! strategy that leaves out HTTP status codes.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the objects of a container are shared (Arc)"
)]

use std::sync::Arc;

use monolog::handler::fingers_crossed::ActivationStrategyInterface;
use monolog::{Level, LogRecord};
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_dependency_injection::class_metadata::ClassRegistry;
use symfony_dependency_injection::exception::Result;
use symfony_event_dispatcher::dependency_injection::{
    declare_subscriber, register_listener_resolver,
};
use symfony_http_foundation::request_stack_object::{self, RequestStackObject};
use symfony_monolog_bridge::formatter::{ConsoleFormatter, ConsoleFormatterOptions};
use symfony_monolog_bridge::handler::fingers_crossed::HttpCodeActivationStrategy;
use symfony_monolog_bridge::handler::{
    ConsoleHandler, ConsoleHandlerOptions, ServerLogHandler, console_handler, server_log_handler,
};

use super::arguments::{Arguments, level_of, string, thrown};
use super::formatters::formatter_value;
use super::handlers::{
    STRATEGY_INTERFACE, activation_strategy_of, console_handler_value, listener_of, made,
    strategy_value,
};

/// `Symfony\\Bridge\\Monolog\\Formatter\\ConsoleFormatter`.
const CONSOLE_FORMATTER: &str = "Symfony\\Bridge\\Monolog\\Formatter\\ConsoleFormatter";
const HTTP_CODE_STRATEGY: &str =
    "Symfony\\Bridge\\Monolog\\Handler\\FingersCrossed\\HttpCodeActivationStrategy";

/// `new $class(...$arguments)`.
type Constructor = fn(Arguments<'_>) -> Result<Value>;

const CLASSES: [(&str, Constructor); 4] = [
    (console_handler::CLASS, console),
    (CONSOLE_FORMATTER, |arguments| {
        let options = formatter_options(&arguments.array(0, "options"));
        let formatter = ConsoleFormatter::new(&options);
        Ok(formatter_value(arguments.class(), Arc::new(formatter)))
    }),
    (HTTP_CODE_STRATEGY, http_code_strategy),
    (server_log_handler::CLASS, |arguments| {
        made(
            arguments,
            ServerLogHandler::new(
                &arguments.required_string(0, "host")?,
                arguments.level(1, "level", Level::Debug),
                arguments.bool(2, "bubble", true),
            ),
        )
    }),
];

/// The classes with their constructors.
pub(super) fn classes() -> impl Iterator<Item = (&'static str, super::Constructor)> {
    CLASSES.into_iter().map(|(class, constructor)| {
        let constructor: super::Constructor =
            Box::new(move |arguments| constructor(Arguments::new(class, arguments)));
        (class, constructor)
    })
}

/// Tells `registry` and the event dispatcher of a container that the
/// console handler listens to the events of the console.
pub(super) fn declare_listeners(registry: &mut ClassRegistry) {
    declare_subscriber(
        registry,
        console_handler::CLASS,
        ConsoleHandler::get_subscribed_events(),
    );
    register_listener_resolver(listener_of);
}

/// The `$options` of `ConsoleFormatter`.
fn formatter_options(options: &PhpArray) -> ConsoleFormatterOptions {
    let get = |name: &str| {
        options
            .get(&Key::from(name))
            .filter(|value| !value.is_null())
    };
    let text = |name: &str| get(name).map(string);
    let flag = |name: &str| get(name).map(Value::is_truthy);
    ConsoleFormatterOptions {
        format: text("format"),
        date_format: text("date_format"),
        colors: flag("colors"),
        multiline: flag("multiline"),
        level_name_format: text("level_name_format"),
        ignore_empty_context_and_extra: flag("ignore_empty_context_and_extra"),
    }
}

/// `new ConsoleHandler(null, $bubble, $verbosityLevelMap,
/// $consoleFormatterOptions, $interactiveOnly)`: the command that runs
/// gives the output.
fn console(arguments: Arguments<'_>) -> Result<Value> {
    let verbosity_level_map = arguments
        .array(2, "verbosityLevelMap")
        .iter()
        .map(|(verbosity, level)| {
            let verbosity = match verbosity {
                Key::Int(verbosity) => *verbosity,
                Key::Str(_) => 0,
            };
            let level = level_of(level).to_level().map_err(|error| thrown(&error))?;
            Ok((verbosity, level))
        })
        .collect::<Result<_>>()?;
    Ok(console_handler_value(ConsoleHandler::new(
        ConsoleHandlerOptions {
            output: None,
            bubble: Some(arguments.bool(1, "bubble", true)),
            verbosity_level_map,
            console_formatter_options: formatter_options(
                &arguments.array(3, "consoleFormatterOptions"),
            ),
            interactive_only: arguments.bool(4, "interactiveOnly", false),
        },
    )))
}

/// The strategy of another service.
struct Inner(Arc<dyn ActivationStrategyInterface>);

impl ActivationStrategyInterface for Inner {
    fn is_handler_activated(&self, record: &LogRecord) -> bool {
        self.0.is_handler_activated(record)
    }
}

/// `new HttpCodeActivationStrategy($requestStack, $exclusions, $inner)`.
fn http_code_strategy(arguments: Arguments<'_>) -> Result<Value> {
    let requests = arguments.object(
        0,
        "requestStack",
        request_stack_object::CLASS,
        RequestStackObject::stack,
    )?;
    let exclusions = arguments
        .array(1, "exclusions")
        .values()
        .filter_map(Value::as_array)
        .cloned()
        .collect();
    let inner = arguments.object(2, "inner", STRATEGY_INTERFACE, activation_strategy_of)?;
    HttpCodeActivationStrategy::new(requests, exclusions, Box::new(Inner(inner)))
        .map(|strategy| strategy_value(arguments.class(), Arc::new(strategy)))
        .map_err(|error| thrown(&error))
}
