//! `FormatterConfiguratorTest`. The handler and formatters are PHP objects
//! as the container would give them: a `StreamHandler` that holds its
//! formatter object, and `LineFormatter`/`JsonFormatter` objects that wrap
//! the monolog port's formatters and are changed in place.
//!
//! Upstream: symfony/monolog-bundle tests/DependencyInjection/FormatterConfiguratorTest.php

use std::sync::Mutex;

use monolog::formatter::{BatchMode, FormatterInterface, JsonFormatter, LineFormatter};
use monolog::throwable::{Frame, ThrowableObject};
use monolog::{JsonSerializableDateTimeImmutable, Level, LogRecord};
use monolog_php_value::value::Thrown as MonologThrown;
use monolog_php_value::{Key as MonologKey, PhpArray as MonologArray};
use php_value::value::{PhpObject, Thrown};
use php_value::{PhpArray, Value};
use symfony_monolog_bundle::dependency_injection::FormatterConfigurator;

const LINE_FORMATTER: &str = "Monolog\\Formatter\\LineFormatter";
const JSON_FORMATTER: &str = "Monolog\\Formatter\\JsonFormatter";

/// A monolog formatter.
#[derive(Debug)]
enum Formatter {
    Line(LineFormatter),
    Json(JsonFormatter),
}

/// A `LineFormatter` or `JsonFormatter` object.
#[derive(Debug)]
struct FormatterObject(Mutex<Formatter>);

impl FormatterObject {
    fn line() -> Value {
        Value::new_object(Self(Mutex::new(Formatter::Line(LineFormatter::new(
            None, None,
        )))))
    }

    fn json() -> Value {
        Value::new_object(Self(Mutex::new(Formatter::Json(JsonFormatter::new(
            BatchMode::Json,
            true,
        )))))
    }

    /// `$formatter->format($record)`.
    fn format(&self, record: &LogRecord) -> String {
        let formatted = match &*self.0.lock().unwrap() {
            Formatter::Line(f) => f.format(record),
            Formatter::Json(f) => f.format(record),
        }
        .unwrap();
        formatted
            .to_php_string()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap()
    }
}

impl PhpObject for FormatterObject {
    fn class(&self) -> &str {
        match &*self.0.lock().unwrap() {
            Formatter::Line(_) => LINE_FORMATTER,
            Formatter::Json(_) => JSON_FORMATTER,
        }
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        [
            self.class(),
            "Monolog\\Formatter\\NormalizerFormatter",
            "Monolog\\Formatter\\FormatterInterface",
        ]
        .iter()
        .any(|c| c.eq_ignore_ascii_case(class.trim_start_matches('\\')))
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let mut formatter = self.0.lock().unwrap();
        match (name, &mut *formatter) {
            ("includeStacktraces", formatter) => {
                let include = arguments.first().is_none_or(Value::is_truthy);
                match formatter {
                    Formatter::Line(f) => {
                        f.include_stacktraces(include, None);
                    }
                    Formatter::Json(f) => {
                        f.include_stacktraces(include);
                    }
                }
            }
            ("setBasePath", Formatter::Line(f)) => {
                let path = arguments
                    .first()
                    .and_then(Value::to_php_string)
                    .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
                f.set_base_path(&path);
            }
            _ => return None,
        }
        drop(formatter);
        Some(Ok(Value::Null))
    }
}

/// A `StreamHandler` object: `setFormatter()` and `getFormatter()`.
#[derive(Debug)]
struct StreamHandlerObject(Mutex<Value>);

impl PhpObject for StreamHandlerObject {
    fn class(&self) -> &'static str {
        "Monolog\\Handler\\StreamHandler"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        [
            "Monolog\\Handler\\StreamHandler",
            "Monolog\\Handler\\AbstractProcessingHandler",
            "Monolog\\Handler\\HandlerInterface",
            "Monolog\\Handler\\FormattableHandlerInterface",
        ]
        .iter()
        .any(|c| c.eq_ignore_ascii_case(class.trim_start_matches('\\')))
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        match name {
            "getFormatter" => Some(Ok(self.0.lock().unwrap().clone())),
            "setFormatter" => {
                *self.0.lock().unwrap() = arguments.first().cloned().unwrap_or_default();
                Some(Ok(Value::Null))
            }
            _ => None,
        }
    }
}

/// `$handler = new StreamHandler('php://memory'); $handler->setFormatter($formatter);`
fn handler(formatter: &Value) -> Value {
    Value::new_object(StreamHandlerObject(Mutex::new(formatter.clone())))
}

/// `$handler->getFormatter()->format($record)` for a record with an
/// exception in its context.
fn format_with_exception(handler: &Value) -> String {
    let Value::Object(handler) = handler else {
        panic!("an object");
    };
    let formatter = handler.call_method("getFormatter", &[]).unwrap().unwrap();
    let Value::Object(formatter) = formatter else {
        panic!("an object");
    };

    // Verify includeStacktraces was called by formatting a record with an exception
    let exception = ThrowableObject::new(MonologThrown::new("Exception", "Test exception", 0))
        .at(file!(), i64::from(line!()))
        .with_trace(vec![Frame {
            file: Some("/var/www/project/vendor/phpunit/phpunit/src/Framework/TestCase.php".into()),
            line: Some(1),
            function: "runTest".into(),
            class: Some("PHPUnit\\Framework\\TestCase".into()),
            call_type: Some("->".into()),
        }]);
    let mut context = MonologArray::new();
    context.insert(MonologKey::from("exception"), exception.object());
    let record = LogRecord::new(
        JsonSerializableDateTimeImmutable::new(true, None),
        "test",
        Level::Error,
        "Test",
        context,
    );
    formatter
        .downcast_ref::<FormatterObject>()
        .expect("a formatter")
        .format(&record)
}

fn is_instance(value: &Value, class: &str) -> bool {
    matches!(value, Value::Object(o) if o.instance_of(class))
}

fn get_formatter(handler: &Value) -> Value {
    let Value::Object(handler) = handler else {
        panic!("an object");
    };
    handler.call_method("getFormatter", &[]).unwrap().unwrap()
}

#[test]
fn testIncludeStacktracesOnLineFormatter() {
    let handler = handler(&FormatterObject::line());

    let configurator = FormatterConfigurator::new(true, None);
    configurator.invoke(&handler).unwrap();

    let output = format_with_exception(&handler);
    assert!(output.contains("[stacktrace]"), "{output}");
}

#[test]
fn testIncludeStacktracesOnJsonFormatter() {
    let handler = handler(&FormatterObject::json());

    let configurator = FormatterConfigurator::new(true, None);
    configurator.invoke(&handler).unwrap();

    let output = format_with_exception(&handler);
    assert!(output.contains("\"trace\":"), "{output}");
}

#[test]
fn testBasePathOnLineFormatter() {
    let handler = handler(&FormatterObject::line());

    let configurator = FormatterConfigurator::new(true, Some("/var/www/project".to_owned()));
    configurator.invoke(&handler).unwrap();

    // Verify basePath was applied by formatting a record with an exception
    // The base path should be stripped from stack trace paths
    let output = format_with_exception(&handler);
    // Just verify the formatter works after basePath was set
    assert!(output.contains("[stacktrace]"), "{output}");
}

#[test]
fn testBasePathAndIncludeStacktraces() {
    let handler = handler(&FormatterObject::line());

    let configurator = FormatterConfigurator::new(true, Some("/var/www/project".to_owned()));
    configurator.invoke(&handler).unwrap();

    assert!(is_instance(&get_formatter(&handler), LINE_FORMATTER));
}

#[test]
fn testBasePathIgnoredOnJsonFormatter() {
    let handler = handler(&FormatterObject::json());

    // base_path only applies to LineFormatter, should not throw
    let configurator = FormatterConfigurator::new(false, Some("/var/www/project".to_owned()));
    configurator.invoke(&handler).unwrap();

    assert!(is_instance(&get_formatter(&handler), JSON_FORMATTER));
}

#[test]
fn testNoConfigurationApplied() {
    let handler = handler(&FormatterObject::line());

    let configurator = FormatterConfigurator::default();
    configurator.invoke(&handler).unwrap();

    assert!(is_instance(&get_formatter(&handler), LINE_FORMATTER));
}
