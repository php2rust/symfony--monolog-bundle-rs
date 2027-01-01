//! Monolog's formatters as services.
//!
//! In PHP a formatter can change after a handler has it
//! (`includeStacktraces()`). [`Formatter`] keeps a formatter that can
//! change behind the shared handle of the handler.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the objects of a container are shared (Arc)"
)]

use std::any::Any;
use std::fmt;
use std::sync::{Arc, RwLock};

use monolog::formatter::{
    BatchMode, FormatterInterface, HtmlFormatter, JsonFormatter, LineFormatter, LogstashFormatter,
    NormalizerFormatter, ScalarFormatter,
};
use monolog::{LogRecord, SharedFormatter};
use php2rs_compatibility_tools::value::value::{PhpObject, Thrown};
use php2rs_compatibility_tools::value::{PhpArray, Value};

use super::arguments::{Arguments, string};
use super::{ignore_poison, is_one_of, no_method};

/// `Monolog\Formatter\FormatterInterface`.
pub const FORMATTER_INTERFACE: &str = "Monolog\\Formatter\\FormatterInterface";
const NORMALIZER: &str = "Monolog\\Formatter\\NormalizerFormatter";
const LINE: &str = "Monolog\\Formatter\\LineFormatter";
const JSON: &str = "Monolog\\Formatter\\JsonFormatter";

/// The formatters that a method call can change.
enum Kind {
    Line(LineFormatter),
    Json(JsonFormatter),
    Fixed(SharedFormatter),
}

impl Kind {
    fn formatter(&self) -> &dyn FormatterInterface {
        match self {
            Self::Line(formatter) => formatter,
            Self::Json(formatter) => formatter,
            Self::Fixed(formatter) => &**formatter,
        }
    }
}

/// A formatter of a class, which method calls can change.
struct Formatter {
    class: String,
    kind: RwLock<Kind>,
}

impl Formatter {
    fn with<T>(&self, read: impl FnOnce(&dyn FormatterInterface) -> T) -> T {
        let kind = self.kind.read().unwrap_or_else(ignore_poison);
        read(kind.formatter())
    }

    /// `$formatter->$name(...$arguments)`, which changes the formatter.
    fn change(&self, name: &str, arguments: &[Value]) -> Result<(), Thrown> {
        let flag = || arguments.first().is_none_or(Value::is_truthy);
        let text = || arguments.first().map_or_default(string);
        let mut kind = self.kind.write().unwrap_or_else(ignore_poison);
        match (&mut *kind, name) {
            (Kind::Line(line), "includestacktraces") => {
                line.include_stacktraces(flag(), None);
            }
            (Kind::Line(line), "allowinlinelinebreaks") => {
                line.allow_inline_line_breaks(flag());
            }
            (Kind::Line(line), "ignoreemptycontextandextra") => {
                line.ignore_empty_context_and_extra(flag());
            }
            (Kind::Line(line), "setbasepath") => {
                line.set_base_path(&text());
            }
            (Kind::Line(line), "setdateformat") => {
                line.normalizer_mut().set_date_format(&text());
            }
            (Kind::Json(json), "includestacktraces") => {
                json.include_stacktraces(flag());
            }
            (Kind::Json(json), "setbasepath") => {
                json.normalizer_mut().set_base_path(&text());
            }
            (Kind::Json(json), "setdateformat") => {
                json.normalizer_mut().set_date_format(&text());
            }
            _ => return Err(no_method(&self.class, name)),
        }
        drop(kind);
        Ok(())
    }
}

impl FormatterInterface for Formatter {
    fn format(&self, record: &LogRecord) -> Result<Value, Thrown> {
        self.with(|formatter| formatter.format(record))
    }

    fn format_batch(&self, records: &[LogRecord]) -> Result<Value, Thrown> {
        self.with(|formatter| formatter.format_batch(records))
    }

    fn get_wrapped_formatter(&self) -> Option<SharedFormatter> {
        self.with(|formatter| formatter.get_wrapped_formatter())
    }

    fn as_any(&self) -> Option<&dyn Any> {
        Some(self)
    }
}

/// A formatter as a PHP object.
struct FormatterObject {
    formatter: Arc<Formatter>,
}

impl fmt::Debug for FormatterObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("FormatterObject")
            .field(&self.formatter.class)
            .finish()
    }
}

/// The methods of [`FormatterObject`].
const METHODS: [&str; 5] = [
    "includeStacktraces",
    "allowInlineLineBreaks",
    "ignoreEmptyContextAndExtra",
    "setBasePath",
    "setDateFormat",
];

impl PhpObject for FormatterObject {
    fn class(&self) -> &str {
        &self.formatter.class
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        is_one_of(
            class,
            &[&self.formatter.class, FORMATTER_INTERFACE, NORMALIZER],
        )
    }

    fn methods(&self) -> Vec<String> {
        METHODS.map(str::to_owned).to_vec()
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        METHODS
            .iter()
            .any(|method| method.eq_ignore_ascii_case(name))
            .then(|| {
                self.formatter
                    .change(&name.to_ascii_lowercase(), arguments)
                    .map(|()| Value::Null)
            })
    }
}

fn value(class: &str, kind: Kind) -> Value {
    Value::new_object(FormatterObject {
        formatter: Arc::new(Formatter {
            class: class.to_owned(),
            kind: RwLock::new(kind),
        }),
    })
}

/// `formatter` as a service of `class`, for a formatter of the
/// application.
pub fn formatter_value(class: &str, formatter: SharedFormatter) -> Value {
    value(class, Kind::Fixed(formatter))
}

/// The formatter of a service.
pub fn formatter_of(value: &Value) -> Option<SharedFormatter> {
    let object = value.as_object()?.downcast_ref::<FormatterObject>()?;
    Some(Arc::clone(&object.formatter) as _)
}

/// The object of the formatter that a handler has. A `LineFormatter` or
/// `JsonFormatter` that the handler made itself becomes one that can
/// change: the handler must then take it ([`formatter_of`]).
pub(super) fn own_formatter(formatter: &SharedFormatter) -> Value {
    let any = formatter.as_any();
    if let Some(line) = any.and_then(|any| any.downcast_ref::<LineFormatter>()) {
        return value(LINE, Kind::Line(line.clone()));
    }
    if let Some(json) = any.and_then(|any| any.downcast_ref::<JsonFormatter>()) {
        return value(JSON, Kind::Json(json.clone()));
    }
    value(FORMATTER_INTERFACE, Kind::Fixed(Arc::clone(formatter)))
}

/// `new $class(...$arguments)`.
type Constructor = fn(Arguments<'_>) -> Kind;

/// The classes of the formatters that need nothing but their arguments.
const CLASSES: [(&str, Constructor); 6] = [
    (LINE, |arguments| {
        let mut line = LineFormatter::new(
            arguments.string(0, "format").as_deref(),
            arguments.string(1, "dateFormat").as_deref(),
        );
        line.allow_inline_line_breaks(arguments.bool(2, "allowInlineLineBreaks", false))
            .ignore_empty_context_and_extra(arguments.bool(3, "ignoreEmptyContextAndExtra", false))
            .include_stacktraces(arguments.bool(4, "includeStacktraces", false), None);
        Kind::Line(line)
    }),
    (JSON, |arguments| {
        let batch_mode = match arguments.int(0, "batchMode") {
            Some(2) => BatchMode::Newlines,
            _ => BatchMode::Json,
        };
        let mut json = JsonFormatter::new(batch_mode, arguments.bool(1, "appendNewline", true));
        json.ignore_empty_context_and_extra(arguments.bool(2, "ignoreEmptyContextAndExtra", false))
            .include_stacktraces(arguments.bool(3, "includeStacktraces", false));
        Kind::Json(json)
    }),
    (NORMALIZER, |arguments| {
        Kind::Fixed(Arc::new(NormalizerFormatter::new(
            arguments.string(0, "dateFormat").as_deref(),
        )))
    }),
    ("Monolog\\Formatter\\ScalarFormatter", |arguments| {
        let mut scalar = ScalarFormatter::default();
        if let Some(format) = arguments.string(0, "dateFormat") {
            scalar.normalizer_mut().set_date_format(&format);
        }
        Kind::Fixed(Arc::new(scalar))
    }),
    ("Monolog\\Formatter\\HtmlFormatter", |arguments| {
        Kind::Fixed(Arc::new(HtmlFormatter::new(
            arguments.string(0, "dateFormat").as_deref(),
        )))
    }),
    ("Monolog\\Formatter\\LogstashFormatter", |arguments| {
        Kind::Fixed(Arc::new(LogstashFormatter::new(
            &arguments.string(0, "applicationName").unwrap_or_default(),
            arguments.string(1, "systemName").as_deref(),
            arguments
                .string(2, "extraKey")
                .as_deref()
                .unwrap_or("extra"),
            arguments
                .string(3, "contextKey")
                .as_deref()
                .unwrap_or("context"),
        )))
    }),
];

/// The formatters with their constructors.
pub(super) fn classes() -> impl Iterator<Item = (&'static str, super::Constructor)> {
    CLASSES.into_iter().map(|(class, constructor)| {
        let constructor: super::Constructor = Box::new(move |arguments| {
            Ok(value(class, constructor(Arguments::new(class, arguments))))
        });
        (class, constructor)
    })
}
