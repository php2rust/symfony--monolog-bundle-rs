//! The constructor arguments of Monolog's classes, read from what the
//! container gives.
//!
//! Upstream: none

use monolog::{Level, LevelSpec};
use php2rs_compatibility_tools::value::value::Thrown;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_dependency_injection::exception::{Error, Result, from_thrown};

/// The arguments of one constructor call.
#[derive(Clone, Copy)]
pub(super) struct Arguments<'a> {
    class: &'static str,
    values: &'a PhpArray,
}

impl<'a> Arguments<'a> {
    /// The arguments of `new $class(...$values)`.
    pub(super) const fn new(class: &'static str, values: &'a PhpArray) -> Self {
        Self { class, values }
    }

    /// The class that is made.
    pub(super) const fn class(self) -> &'static str {
        self.class
    }

    /// The argument at `position` or named `name`; `None` when it is not
    /// given, or `null` (each parameter with a default takes it then).
    pub(super) fn get(self, position: i64, name: &str) -> Option<Value> {
        self.values
            .get(&Key::Int(position))
            .or_else(|| self.values.get(&Key::from(name)))
            .filter(|value| !value.is_null())
            .cloned()
    }

    /// A `string` argument.
    pub(super) fn string(self, position: i64, name: &str) -> Option<String> {
        self.get(position, name).map(|value| string(&value))
    }

    /// A `string` argument without a default.
    pub(super) fn required_string(self, position: i64, name: &str) -> Result<String> {
        self.string(position, name)
            .ok_or_else(|| self.type_error(position, name, "string"))
    }

    /// A `bool` argument.
    pub(super) fn bool(self, position: i64, name: &str, default: bool) -> bool {
        self.get(position, name)
            .map_or(default, |value| value.is_truthy())
    }

    /// An `int` argument.
    pub(super) fn int(self, position: i64, name: &str) -> Option<i64> {
        match self.get(position, name)? {
            Value::Int(value) => Some(value),
            value => string(&value).trim().parse().ok(),
        }
    }

    /// An `int` argument that counts something; 0 when it is not given.
    pub(super) fn count(self, position: i64, name: &str) -> usize {
        self.int(position, name)
            .and_then(|count| usize::try_from(count).ok())
            .unwrap_or_default()
    }

    /// An `array` argument; empty when it is not given.
    pub(super) fn array(self, position: i64, name: &str) -> PhpArray {
        match self.get(position, name) {
            Some(Value::Array(array)) => array,
            _ => PhpArray::new(),
        }
    }

    /// An `int|string|Level` argument.
    pub(super) fn level(self, position: i64, name: &str, default: Level) -> LevelSpec {
        self.get(position, name)
            .map_or(LevelSpec::Level(default), |value| level_of(&value))
    }

    /// An argument that `of` reads from an object of the type `expected`.
    pub(super) fn object<T>(
        self,
        position: i64,
        name: &str,
        expected: &str,
        of: impl FnOnce(&Value) -> Option<T>,
    ) -> Result<T> {
        self.get(position, name)
            .as_ref()
            .and_then(of)
            .ok_or_else(|| self.type_error(position, name, expected))
    }

    /// PHP's `TypeError` for the argument at `position`.
    fn type_error(self, position: i64, name: &str, expected: &str) -> Error {
        let given = self.get(position, name).unwrap_or_default();
        from_thrown(
            "TypeError",
            &format!(
                "{}::__construct(): Argument #{} (${name}) must be of type {expected}, {} given",
                self.class,
                position + 1,
                given.debug_type()
            ),
        )
    }
}

/// `int|string|Level $level`.
pub(super) fn level_of(value: &Value) -> LevelSpec {
    match value {
        Value::Int(level) => LevelSpec::Int(*level),
        value => LevelSpec::Name(string(value)),
    }
}

/// The text of a value.
pub(super) fn string(value: &Value) -> String {
    value
        .to_php_string_or_stringable()
        .map_or_default(|text| text.to_string_lossy().into_owned())
}

/// A thrown PHP error as the container's.
pub(super) fn thrown(error: &Thrown) -> Error {
    from_thrown(&error.class, &error.message.to_string_lossy())
}

/// PHP's `TypeError` for an argument of a method.
pub(super) fn method_type_error(class: &str, method: &str, expected: &str) -> Thrown {
    Thrown::new(
        "TypeError",
        format!("{class}::{method}(): Argument #1 must be of type {expected}"),
        0,
    )
}
