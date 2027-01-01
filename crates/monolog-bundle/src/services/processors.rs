//! Monolog's processors as services.
//!
//! Upstream: none

use std::fmt;
use std::result::Result as StdResult;

use monolog::processor::{
    HostnameProcessor, IntrospectionProcessor, MemoryPeakUsageProcessor, MemoryUsage,
    MemoryUsageProcessor, ProcessIdProcessor, PsrLogMessageProcessor, TagProcessor, UidProcessor,
};
use monolog::{Level, SharedProcessor, shared};
use php2rs_compatibility_tools::value::value::{PhpObject, Thrown};
use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_dependency_injection::exception::Result;

use super::arguments::{Arguments, string, thrown};
use super::{RESETTABLE_INTERFACE, is_one_of};

/// `Monolog\Processor\ProcessorInterface`.
pub const PROCESSOR_INTERFACE: &str = "Monolog\\Processor\\ProcessorInterface";

/// A processor as a PHP object.
struct ProcessorObject {
    class: String,
    processor: SharedProcessor,
}

impl fmt::Debug for ProcessorObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ProcessorObject").field(&self.class).finish()
    }
}

impl PhpObject for ProcessorObject {
    fn class(&self) -> &str {
        &self.class
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        is_one_of(
            class,
            &[&self.class, PROCESSOR_INTERFACE, RESETTABLE_INTERFACE],
        )
    }

    fn methods(&self) -> Vec<String> {
        vec!["__invoke".to_owned(), "reset".to_owned()]
    }

    fn call_method(&self, name: &str, _arguments: &[Value]) -> Option<StdResult<Value, Thrown>> {
        name.eq_ignore_ascii_case("reset").then(|| {
            self.processor.reset();
            Ok(Value::Null)
        })
    }
}

/// `processor` as a service of `class`, for a processor of the
/// application.
pub fn processor_value(class: &str, processor: SharedProcessor) -> Value {
    Value::new_object(ProcessorObject {
        class: class.to_owned(),
        processor,
    })
}

/// The processor of a service, which can also be a callable
/// `[$service, $method]`.
pub fn processor_of(value: &Value) -> Option<SharedProcessor> {
    if let Value::Array(callable) = value {
        return processor_of(callable.values().next()?);
    }
    let object = value.as_object()?.downcast_ref::<ProcessorObject>()?;
    Some(SharedProcessor::clone(&object.processor))
}

/// `new $class(...$arguments)`.
type Constructor = fn(Arguments<'_>) -> Result<SharedProcessor>;

/// The classes of the processors that need nothing but their arguments.
const CLASSES: [(&str, Constructor); 8] = [
    ("Monolog\\Processor\\PsrLogMessageProcessor", |arguments| {
        Ok(shared(PsrLogMessageProcessor::new(
            arguments.string(0, "dateFormat").as_deref(),
            arguments.bool(1, "removeUsedContextFields", false),
        )))
    }),
    ("Monolog\\Processor\\UidProcessor", |arguments| {
        UidProcessor::new(arguments.int(0, "length").unwrap_or(7))
            .map(|processor| shared(processor) as SharedProcessor)
            .map_err(|error| thrown(&error))
    }),
    ("Monolog\\Processor\\IntrospectionProcessor", |arguments| {
        IntrospectionProcessor::new(
            arguments.level(0, "level", Level::Debug),
            arguments
                .array(1, "skipClassesPartials")
                .values()
                .map(string)
                .collect(),
            arguments.count(2, "skipStackFramesCount"),
        )
        .map(|processor| shared(processor) as SharedProcessor)
        .map_err(|error| thrown(&error))
    }),
    ("Monolog\\Processor\\MemoryUsageProcessor", |arguments| {
        Ok(shared(MemoryUsageProcessor(memory_usage(arguments))))
    }),
    (
        "Monolog\\Processor\\MemoryPeakUsageProcessor",
        |arguments| Ok(shared(MemoryPeakUsageProcessor(memory_usage(arguments)))),
    ),
    ("Monolog\\Processor\\ProcessIdProcessor", |_| {
        Ok(shared(ProcessIdProcessor))
    }),
    ("Monolog\\Processor\\HostnameProcessor", |_| {
        Ok(shared(HostnameProcessor::new()))
    }),
    ("Monolog\\Processor\\TagProcessor", |arguments| {
        Ok(shared(TagProcessor::new(arguments.array(0, "tags"))))
    }),
];

/// The two arguments of `MemoryProcessor`.
fn memory_usage(arguments: Arguments<'_>) -> MemoryUsage {
    MemoryUsage {
        real_usage: arguments.bool(0, "realUsage", true),
        use_formatting: arguments.bool(1, "useFormatting", true),
    }
}

/// The processors with their constructors.
pub(super) fn classes() -> impl Iterator<Item = (&'static str, super::Constructor)> {
    CLASSES.into_iter().map(|(class, constructor)| {
        let constructor: super::Constructor = Box::new(move |arguments| {
            constructor(Arguments::new(class, arguments))
                .map(|processor| processor_value(class, processor))
        });
        (class, constructor)
    })
}
