//! Port of Symfony\Bundle\MonologBundle\DependencyInjection\FormatterConfigurator:
//! the service configurator that sets formatter options on a handler.
//!
//! The handler is whatever object the container gives: `getFormatter()`,
//! `includeStacktraces()` and `setBasePath()` are method calls on it and
//! on its formatter, and `instanceof` asks the object, as PHP does. The
//! formatter is changed in place, so every holder of it sees the change.
//!
//! Symfony source copyright (c) Fabien Potencier; distributed under MIT.
//!
//! Upstream: symfony/monolog-bundle src/DependencyInjection/FormatterConfigurator.php

use php2rs_compatibility_tools::value::value::{PhpObject, Thrown};
use php2rs_compatibility_tools::value::{PhpArray, Value};

use crate::object::{call, instance_of};

/// `FormatterConfigurator::class`.
pub const CLASS: &str =
    "Symfony\\Bundle\\MonologBundle\\DependencyInjection\\FormatterConfigurator";

/// `HandlerInterface::class`.
const HANDLER_INTERFACE: &str = "Monolog\\Handler\\HandlerInterface";
/// `JsonFormatter::class`.
const JSON_FORMATTER: &str = "Monolog\\Formatter\\JsonFormatter";
/// `LineFormatter::class`.
const LINE_FORMATTER: &str = "Monolog\\Formatter\\LineFormatter";

/// `final class FormatterConfigurator`.
#[derive(Debug, Clone, Default)]
pub struct FormatterConfigurator {
    include_stacktraces: bool,
    base_path: Option<String>,
}

impl FormatterConfigurator {
    /// `new FormatterConfigurator($includeStacktraces, $basePath)`.
    pub const fn new(include_stacktraces: bool, base_path: Option<String>) -> Self {
        Self {
            include_stacktraces,
            base_path,
        }
    }

    /// `__invoke($handler)`.
    pub fn invoke(&self, handler: &Value) -> Result<(), Thrown> {
        if !instance_of(handler, HANDLER_INTERFACE) {
            return Err(Thrown::new(
                "TypeError",
                format!(
                    "{CLASS}::__invoke(): Argument #1 ($handler) must be of type {HANDLER_INTERFACE}, {} given",
                    handler.debug_type()
                ),
                0,
            ));
        }
        let formatter = call(handler, "getFormatter", &[])?;

        if self.include_stacktraces
            && (instance_of(&formatter, LINE_FORMATTER) || instance_of(&formatter, JSON_FORMATTER))
        {
            call(&formatter, "includeStacktraces", &[])?;
        }

        if let Some(base_path) = &self.base_path
            && instance_of(&formatter, LINE_FORMATTER)
        {
            call(
                &formatter,
                "setBasePath",
                &[Value::from(base_path.as_str())],
            )?;
        }
        Ok(())
    }
}

impl PhpObject for FormatterConfigurator {
    fn class(&self) -> &str {
        CLASS
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        class.trim_start_matches('\\').eq_ignore_ascii_case(CLASS)
    }

    fn methods(&self) -> Vec<String> {
        vec!["__construct".to_owned(), "__invoke".to_owned()]
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        name.eq_ignore_ascii_case("__invoke").then(|| {
            self.invoke(arguments.first().unwrap_or(&Value::Null))
                .map(|()| Value::Null)
        })
    }
}
