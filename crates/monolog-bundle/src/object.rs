//! PHP's dynamic object operations on the values the container gives: a
//! method call (`$object->$method(...)`), `instanceof`, and `foreach`
//! over an iterable (an array, the container's `RewindableGenerator`, or
//! an `IteratorAggregate`).
//!
//! Upstream: none

use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::value::Thrown;
use symfony_dependency_injection::argument::RewindableGenerator;
use symfony_dependency_injection::service_object;

/// `$target->$method(...$arguments)`, or PHP's `Error` for a call on a
/// non-object or to an undefined method. A container service object
/// (`ServiceObject`) is reached through its own method table.
pub fn call(target: &Value, method: &str, arguments: &[Value]) -> Result<Value, Thrown> {
    service_object::call_method(target, method, arguments)
        .map_err(|e| Thrown::new(e.class(), e.message(), e.code()))
}

/// `$value instanceof $class`.
pub fn instance_of(value: &Value, class: &str) -> bool {
    matches!(value, Value::Object(object) if object.instance_of(class))
}

/// `foreach ($iterable as $value)`: the values, in order.
pub fn values(iterable: &Value) -> Result<Vec<Value>, Thrown> {
    match iterable {
        Value::Array(array) => Ok(array.values().cloned().collect()),
        Value::Object(object) => {
            if let Some(generator) = object.downcast_ref::<RewindableGenerator>() {
                return generator
                    .get_iterator()
                    .map(|pair| {
                        pair.map(|(_, value)| value)
                            .map_err(|e| Thrown::new(e.class(), e.message(), e.code()))
                    })
                    .collect();
            }
            values(&call(iterable, "getIterator", &[])?)
        }
        other => Err(Thrown::new(
            "TypeError",
            format!(
                "foreach() argument must be of type array|object, {} given",
                other.debug_type()
            ),
            0,
        )),
    }
}
