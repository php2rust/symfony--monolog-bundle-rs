//! Monolog's handlers as services.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the objects of a container are shared (Arc)"
)]

use std::fmt;
use std::result::Result as StdResult;
use std::sync::{Arc, Mutex};

use monolog::handler::abstract_syslog_handler::LOG_USER;
use monolog::handler::fingers_crossed::{
    ActivationStrategyInterface, ChannelLevelActivationStrategy, ErrorLevelActivationStrategy,
};
use monolog::handler::{
    AcceptedLevels, Activation, BufferHandler, BufferHandlerOptions, DeduplicationHandler,
    DeduplicationOptions, ErrorLogHandler, FallbackGroupHandler, FilterHandler,
    FingersCrossedHandler, FingersCrossedOptions, GroupHandler, HandlerInterface, NoopHandler,
    NullHandler, RotatingFileHandler, RotatingFileOptions, SamplingHandler, StreamHandler,
    StreamHandlerOptions, SyslogHandler, TestHandler, WhatFailureGroupHandler,
};
use monolog::{Level, LevelSpec, SharedFormatter, SharedHandler, shared};
use php2rs_compatibility_tools::value::value::{PhpObject, Thrown};
use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_dependency_injection::bundle_support::service::Service;
use symfony_dependency_injection::exception::{Result, from_thrown};
use symfony_event_dispatcher::Callable;
use symfony_monolog_bridge::handler::{ConsoleHandler, console_handler};

use super::arguments::{Arguments, level_of, method_type_error, string, thrown};
use super::formatters::{FORMATTER_INTERFACE, formatter_of, own_formatter};
use super::processors::{PROCESSOR_INTERFACE, processor_of};
use super::{RESETTABLE_INTERFACE, ignore_poison, is_one_of, no_method};

/// `Monolog\Handler\HandlerInterface`.
pub const HANDLER_INTERFACE: &str = "Monolog\\Handler\\HandlerInterface";
pub(super) const PROCESSABLE_INTERFACE: &str = "Monolog\\Handler\\ProcessableHandlerInterface";
const FORMATTABLE_INTERFACE: &str = "Monolog\\Handler\\FormattableHandlerInterface";
pub(super) const STRATEGY_INTERFACE: &str =
    "Monolog\\Handler\\FingersCrossed\\ActivationStrategyInterface";
const EVENT_SUBSCRIBER_INTERFACE: &str =
    "Symfony\\Component\\EventDispatcher\\EventSubscriberInterface";
const ERROR_LEVEL_STRATEGY: &str = "Monolog\\Handler\\FingersCrossed\\ErrorLevelActivationStrategy";
const CHANNEL_LEVEL_STRATEGY: &str =
    "Monolog\\Handler\\FingersCrossed\\ChannelLevelActivationStrategy";

/// `LOG_PID`.
const LOG_PID: i64 = 1;

/// `setFormatter()` of a group.
type SetFormatter = Box<dyn Fn(&SharedFormatter) -> StdResult<(), Thrown> + Send + Sync>;

/// What the class of a handler has beside the interfaces.
enum Own {
    /// Nothing.
    Nothing,
    /// `RotatingFileHandler::setFilenameFormat()`.
    Rotating(Arc<RotatingFileHandler>),
    /// `setFormatter()` of a group: it is not a
    /// `FormattableHandlerInterface`.
    Group(SetFormatter),
    /// The events of the console that the handler listens to.
    Console(Arc<ConsoleHandler>),
}

/// A handler as a PHP object.
struct HandlerObject {
    class: String,
    handler: SharedHandler,
    own: Own,
    /// The formatter object that the handler has, when a method call gave
    /// it or asked for it.
    formatter: Mutex<Option<Value>>,
}

impl fmt::Debug for HandlerObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("HandlerObject").field(&self.class).finish()
    }
}

impl HandlerObject {
    fn push_processor(&self, arguments: &[Value]) -> StdResult<(), Thrown> {
        let processor = arguments
            .first()
            .and_then(processor_of)
            .ok_or_else(|| method_type_error(&self.class, "pushProcessor", PROCESSOR_INTERFACE))?;
        self.handler
            .as_processable()
            .ok_or_else(|| no_method(&self.class, "pushProcessor"))?
            .push_processor(processor);
        Ok(())
    }

    fn set_formatter(&self, value: &Value) -> StdResult<(), Thrown> {
        let formatter = formatter_of(value)
            .ok_or_else(|| method_type_error(&self.class, "setFormatter", FORMATTER_INTERFACE))?;
        match (&self.own, self.handler.as_formattable()) {
            (Own::Group(set_formatter), _) => set_formatter(&formatter)?,
            (_, Some(handler)) => handler.set_formatter(formatter)?,
            (_, None) => return Err(no_method(&self.class, "setFormatter")),
        }
        *self.formatter.lock().unwrap_or_else(ignore_poison) = Some(value.clone());
        Ok(())
    }

    /// `getFormatter()`: an object that can change the formatter of the
    /// handler.
    fn get_formatter(&self) -> StdResult<Value, Thrown> {
        let known = self.formatter.lock().unwrap_or_else(ignore_poison).clone();
        if let Some(known) = known {
            return Ok(known);
        }
        let formatter = self
            .handler
            .as_formattable()
            .ok_or_else(|| no_method(&self.class, "getFormatter"))?
            .get_formatter()?;
        let formatter = own_formatter(&formatter);
        self.set_formatter(&formatter)?;
        Ok(formatter)
    }

    fn set_filename_format(&self, arguments: &[Value]) -> StdResult<(), Thrown> {
        let text = |index: usize| arguments.get(index).map_or_default(string);
        let Own::Rotating(handler) = &self.own else {
            return Err(no_method(&self.class, "setFilenameFormat"));
        };
        handler.set_filename_format(&text(0), &text(1)).map(drop)
    }
}

impl PhpObject for HandlerObject {
    fn class(&self) -> &str {
        &self.class
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        is_one_of(
            class,
            &[&self.class, HANDLER_INTERFACE, RESETTABLE_INTERFACE],
        ) || (self.handler.as_processable().is_some() && is_one_of(class, &[PROCESSABLE_INTERFACE]))
            || (self.handler.as_formattable().is_some()
                && is_one_of(class, &[FORMATTABLE_INTERFACE]))
            || (matches!(self.own, Own::Console(_))
                && is_one_of(class, &[EVENT_SUBSCRIBER_INTERFACE]))
    }

    fn methods(&self) -> Vec<String> {
        let mut methods = vec!["close", "reset"];
        if self.handler.as_processable().is_some() {
            methods.push("pushProcessor");
        }
        if self.handler.as_formattable().is_some() {
            methods.extend(["setFormatter", "getFormatter"]);
        }
        match self.own {
            Own::Nothing | Own::Console(_) => {}
            Own::Rotating(_) => methods.push("setFilenameFormat"),
            Own::Group(_) => methods.push("setFormatter"),
        }
        methods.into_iter().map(str::to_owned).collect()
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<StdResult<Value, Thrown>> {
        let done = |result: StdResult<(), Thrown>| Some(result.map(|()| Value::Null));
        match name.to_ascii_lowercase().as_str() {
            "close" => done(self.handler.close()),
            "reset" => {
                self.handler.reset();
                done(Ok(()))
            }
            "pushprocessor" => done(self.push_processor(arguments)),
            "setformatter" => done(self.set_formatter(arguments.first().unwrap_or(&Value::Null))),
            "getformatter" => Some(self.get_formatter()),
            "setfilenameformat" => done(self.set_filename_format(arguments)),
            _ => None,
        }
    }
}

/// `handler` as a service of `class`, for a handler of the application.
pub fn handler_value(class: &str, handler: SharedHandler) -> Value {
    object(class, handler, Own::Nothing)
}

fn object(class: &str, handler: SharedHandler, own: Own) -> Value {
    Value::new_object(HandlerObject {
        class: class.to_owned(),
        handler,
        own,
        formatter: Mutex::new(None),
    })
}

/// The handler of a service.
pub fn handler_of(value: &Value) -> Option<SharedHandler> {
    let object = value.as_object()?.downcast_ref::<HandlerObject>()?;
    Some(Arc::clone(&object.handler))
}

/// A `ConsoleHandler` as a service.
pub(super) fn console_handler_value(handler: ConsoleHandler) -> Value {
    let handler = Arc::new(handler);
    object(
        console_handler::CLASS,
        Arc::clone(&handler) as _,
        Own::Console(handler),
    )
}

/// What the event dispatcher of a container calls for a handler that
/// listens to events.
pub(super) fn listener_of(value: &Value) -> Option<Arc<dyn Callable>> {
    let object = value.as_object()?.downcast_ref::<HandlerObject>()?;
    match &object.own {
        Own::Console(handler) => Some(Arc::clone(handler) as _),
        _ => None,
    }
}

/// `new $class(...$arguments)`.
type Constructor = fn(Arguments<'_>) -> Result<Value>;

/// The classes of the handlers that need nothing but their arguments and
/// other handlers.
const CLASSES: [(&str, Constructor); 17] = [
    ("Monolog\\Handler\\StreamHandler", stream),
    ("Monolog\\Handler\\RotatingFileHandler", rotating_file),
    ("Monolog\\Handler\\FingersCrossedHandler", fingers_crossed),
    ("Monolog\\Handler\\FilterHandler", filter),
    ("Monolog\\Handler\\BufferHandler", buffer),
    ("Monolog\\Handler\\DeduplicationHandler", deduplication),
    ("Monolog\\Handler\\SamplingHandler", sampling),
    ("Monolog\\Handler\\GroupHandler", |arguments| {
        group(arguments, GroupHandler::new, GroupHandler::set_formatter)
    }),
    ("Monolog\\Handler\\WhatFailureGroupHandler", |arguments| {
        group(
            arguments,
            WhatFailureGroupHandler::new,
            WhatFailureGroupHandler::set_formatter,
        )
    }),
    ("Monolog\\Handler\\FallbackGroupHandler", |arguments| {
        group(
            arguments,
            FallbackGroupHandler::new,
            FallbackGroupHandler::set_formatter,
        )
    }),
    ("Monolog\\Handler\\SyslogHandler", syslog),
    ("Monolog\\Handler\\ErrorLogHandler", |arguments| {
        made(
            arguments,
            ErrorLogHandler::new(
                arguments.int(0, "messageType").unwrap_or_default(),
                arguments.level(1, "level", Level::Debug),
                arguments.bool(2, "bubble", true),
                arguments.bool(3, "expandNewlines", false),
            ),
        )
    }),
    ("Monolog\\Handler\\TestHandler", |arguments| {
        made(
            arguments,
            TestHandler::new(
                arguments.level(0, "level", Level::Debug),
                arguments.bool(1, "bubble", true),
            ),
        )
    }),
    ("Monolog\\Handler\\NullHandler", |arguments| {
        made(
            arguments,
            NullHandler::new(arguments.level(0, "level", Level::Debug)),
        )
    }),
    ("Monolog\\Handler\\NoopHandler", |arguments| {
        Ok(handler_value(arguments.class(), shared(NoopHandler)))
    }),
    (ERROR_LEVEL_STRATEGY, |arguments| {
        ErrorLevelActivationStrategy::new(arguments.level(0, "actionLevel", Level::Warning))
            .map(|strategy| strategy_value(arguments.class(), Arc::new(strategy)))
            .map_err(|error| thrown(&error))
    }),
    (CHANNEL_LEVEL_STRATEGY, |arguments| {
        ChannelLevelActivationStrategy::new(
            arguments.level(0, "defaultActionLevel", Level::Warning),
            arguments
                .array(1, "channelToActionLevel")
                .iter()
                .map(|(channel, level)| (string(&channel.to_value()), level_of(level))),
        )
        .map(|strategy| strategy_value(arguments.class(), Arc::new(strategy)))
        .map_err(|error| thrown(&error))
    }),
];

/// The handlers with their constructors.
pub(super) fn classes() -> impl Iterator<Item = (&'static str, super::Constructor)> {
    CLASSES.into_iter().map(|(class, constructor)| {
        let constructor: super::Constructor =
            Box::new(move |arguments| constructor(Arguments::new(class, arguments)));
        (class, constructor)
    })
}

/// The service of a handler whose constructor can throw.
pub(super) fn made(
    arguments: Arguments<'_>,
    handler: StdResult<impl HandlerInterface + 'static, Thrown>,
) -> Result<Value> {
    handler
        .map(|handler| handler_value(arguments.class(), shared(handler)))
        .map_err(|error| thrown(&error))
}

/// The `$handler` argument of a handler that wraps another one.
fn nested(arguments: Arguments<'_>) -> Result<SharedHandler> {
    arguments.object(0, "handler", HANDLER_INTERFACE, handler_of)
}

/// The arguments of `StreamHandler` from `$level` on.
fn stream_options(arguments: Arguments<'_>, first: i64) -> StreamHandlerOptions {
    StreamHandlerOptions {
        level: arguments.level(first, "level", Level::Debug),
        bubble: arguments.bool(first + 1, "bubble", true),
        file_permission: arguments
            .int(first + 2, "filePermission")
            .and_then(|mode| u32::try_from(mode).ok()),
        use_locking: arguments.bool(first + 3, "useLocking", false),
        ..StreamHandlerOptions::default()
    }
}

fn stream(arguments: Arguments<'_>) -> Result<Value> {
    let mut options = stream_options(arguments, 1);
    if let Some(mode) = arguments.string(5, "fileOpenMode") {
        options.file_open_mode = mode;
    }
    let url = arguments.required_string(0, "stream")?;
    made(
        arguments,
        StreamHandler::with_options(Some(url.into()), options),
    )
}

fn rotating_file(arguments: Arguments<'_>) -> Result<Value> {
    let mut options = RotatingFileOptions {
        max_files: arguments.count(1, "maxFiles"),
        stream: stream_options(arguments, 2),
        ..RotatingFileOptions::default()
    };
    if let Some(format) = arguments.string(6, "dateFormat") {
        options.date_format = format;
    }
    if let Some(format) = arguments.string(7, "filenameFormat") {
        options.filename_format = format;
    }
    let filename = arguments.required_string(0, "filename")?;
    let handler = RotatingFileHandler::with_options(&filename, options)
        .map(Arc::new)
        .map_err(|error| thrown(&error))?;
    Ok(object(
        arguments.class(),
        Arc::clone(&handler) as _,
        Own::Rotating(handler),
    ))
}

fn fingers_crossed(arguments: Arguments<'_>) -> Result<Value> {
    let activation =
        arguments
            .get(1, "activationStrategy")
            .map_or_else(Activation::default, |value| {
                activation_strategy_of(&value)
                    .map_or_else(|| Activation::Level(level_of(&value)), Activation::Strategy)
            });
    let options = FingersCrossedOptions {
        activation,
        buffer_size: arguments.count(2, "bufferSize"),
        bubble: arguments.bool(3, "bubble", true),
        stop_buffering: arguments.bool(4, "stopBuffering", true),
        passthru_level: arguments
            .get(5, "passthruLevel")
            .map(|level| level_of(&level)),
    };
    made(
        arguments,
        FingersCrossedHandler::with_options(nested(arguments)?, &options),
    )
}

fn filter(arguments: Arguments<'_>) -> Result<Value> {
    let levels = match arguments.get(1, "minLevelOrList") {
        Some(Value::Array(levels)) => AcceptedLevels::List(levels.values().map(level_of).collect()),
        min => AcceptedLevels::Range(
            min.map_or(LevelSpec::Level(Level::Debug), |min| level_of(&min)),
            arguments.level(2, "maxLevel", Level::Emergency),
        ),
    };
    made(
        arguments,
        FilterHandler::new(
            nested(arguments)?,
            levels,
            arguments.bool(3, "bubble", true),
        ),
    )
}

fn buffer(arguments: Arguments<'_>) -> Result<Value> {
    let options = BufferHandlerOptions {
        buffer_limit: arguments.count(1, "bufferLimit"),
        level: arguments
            .level(2, "level", Level::Debug)
            .to_level()
            .map_err(|error| thrown(&error))?,
        bubble: arguments.bool(3, "bubble", true),
        flush_on_overflow: arguments.bool(4, "flushOnOverflow", false),
    };
    Ok(handler_value(
        arguments.class(),
        shared(BufferHandler::with_options(nested(arguments)?, options)),
    ))
}

fn deduplication(arguments: Arguments<'_>) -> Result<Value> {
    let options = DeduplicationOptions {
        store: arguments.string(1, "deduplicationStore").map(Into::into),
        level: arguments.level(2, "deduplicationLevel", Level::Error),
        time: arguments.int(3, "time").unwrap_or(60),
        bubble: arguments.bool(4, "bubble", true),
    };
    made(
        arguments,
        DeduplicationHandler::new(nested(arguments)?, options),
    )
}

fn sampling(arguments: Arguments<'_>) -> Result<Value> {
    let factor = arguments.int(1, "factor").unwrap_or(1);
    Ok(handler_value(
        arguments.class(),
        shared(SamplingHandler::new(nested(arguments)?, factor)),
    ))
}

/// A handler that gives its records to several others.
fn group<H: HandlerInterface + 'static>(
    arguments: Arguments<'_>,
    new: fn(Vec<SharedHandler>, bool) -> H,
    set_formatter: for<'a> fn(&'a H, &SharedFormatter) -> StdResult<&'a H, Thrown>,
) -> Result<Value> {
    let handlers = arguments
        .array(0, "handlers")
        .values()
        .map(|handler| {
            handler_of(handler).ok_or_else(|| {
                from_thrown(
                    "InvalidArgumentException",
                    "The first argument of the GroupHandler must be an array of HandlerInterface instances.",
                )
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let handler = Arc::new(new(handlers, arguments.bool(1, "bubble", true)));
    let own = Arc::clone(&handler);
    Ok(object(
        arguments.class(),
        handler,
        Own::Group(Box::new(move |formatter| {
            set_formatter(&own, formatter).map(drop)
        })),
    ))
}

fn syslog(arguments: Arguments<'_>) -> Result<Value> {
    let ident = arguments.required_string(0, "ident")?;
    let level = arguments.level(2, "level", Level::Debug);
    let bubble = arguments.bool(3, "bubble", true);
    let logopts = arguments.int(4, "logopts").unwrap_or(LOG_PID);
    let handler = match arguments.get(1, "facility") {
        Some(Value::Int(facility)) => {
            SyslogHandler::with_options(&ident, facility, level, bubble, logopts)
        }
        Some(facility) => {
            SyslogHandler::with_options(&ident, string(&facility).as_str(), level, bubble, logopts)
        }
        None => SyslogHandler::with_options(&ident, LOG_USER, level, bubble, logopts),
    };
    made(arguments, handler)
}

/// An activation strategy as a service of `class`.
pub fn strategy_value(class: &str, strategy: Arc<dyn ActivationStrategyInterface>) -> Value {
    Service::new(class, strategy)
        .implementing(&[STRATEGY_INTERFACE])
        .into_value()
}

/// The activation strategy of a service.
pub(super) fn activation_strategy_of(
    value: &Value,
) -> Option<Arc<dyn ActivationStrategyInterface>> {
    Service::<Arc<dyn ActivationStrategyInterface>>::of(value).cloned()
}
