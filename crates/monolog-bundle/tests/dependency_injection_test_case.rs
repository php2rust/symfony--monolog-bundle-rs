//! The assertions the extension tests share.
//!
//! `assertEquals()` compares loosely: two values are compared as the
//! recorders dump them, a number equal to a numeric string.
//!
//! Upstream: symfony/monolog-bundle tests/DependencyInjection/DependencyInjectionTestCase.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use serde_json::Value as Json;
use symfony_dependency_injection::Definition;

use crate::dump::value;

/// `assertEquals($expected, $actual)` on two dumped values.
pub fn loose_eq(expected: &Json, actual: &Json) -> bool {
    if let (Some(a), Some(b)) = (array_pairs(expected), array_pairs(actual)) {
        // PHPUnit's array comparison: by key, in any order.
        return a.len() == b.len()
            && a.iter().all(|pair| {
                b.iter()
                    .find(|other| other[0] == pair[0])
                    .is_some_and(|other| loose_eq(&pair[1], &other[1]))
            });
    }
    match (expected, actual) {
        (Json::Array(a), Json::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| loose_eq(x, y))
        }
        (Json::Object(a), Json::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(k, x)| b.get(k).is_some_and(|y| loose_eq(x, y)))
        }
        (Json::Number(n), Json::String(s)) | (Json::String(s), Json::Number(n)) => {
            s.parse::<f64>().ok() == n.as_f64()
        }
        _ => expected == actual,
    }
}

/// `assertEquals($expected, $actual)` on two values.
pub fn assert_equals(expected: &Value, actual: &Value, message: &str) {
    let (e, a) = (value(expected), value(actual));
    assert!(loose_eq(&e, &a), "{message}\nexpected: {e}\nactual:   {a}");
}

/// `assertDICDefinitionClass($definition, $expectedClass)`.
pub fn assert_dic_definition_class(definition: &Definition, expected_class: &str) {
    assert_eq!(
        Some(expected_class),
        definition.class().as_deref(),
        "Expected Class of the DIC Container Service Definition is wrong."
    );
}

/// `assertDICConstructorArguments($definition, $args)`.
pub fn assert_dic_constructor_arguments(definition: &Definition, args: PhpArray) {
    assert_equals(
        &Value::Array(args),
        &Value::Array(definition.arguments()),
        &format!(
            "Expected and actual DIC Service constructor arguments of definition '{}' don't match.",
            definition.class().unwrap_or_default()
        ),
    );
}

/// `assertDICDefinitionMethodCallAt($pos, $definition, $methodName,
/// $params)`.
pub fn assert_dic_definition_method_call_at(
    pos: i64,
    definition: &Definition,
    method_name: &str,
    params: Option<PhpArray>,
) {
    let calls = definition.method_calls();
    let call = calls
        .get(&pos.into())
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let Some(name) = call.get(&0.into()) else {
        panic!("Method '{method_name}' is expected to be called at position {pos}.");
    };
    assert_equals(
        &Value::from(method_name),
        name,
        &format!("Method '{method_name}' is expected to be called at position {pos}."),
    );

    if let Some(params) = params {
        assert_equals(
            &Value::Array(params),
            call.get(&1.into()).unwrap_or(&Value::Null),
            &format!(
                "Expected parameters to methods '{method_name}' do not match the actual parameters."
            ),
        );
    }
}

/// The `[key, value]` pairs of a dumped PHP array.
fn array_pairs(dumped: &Json) -> Option<&Vec<Json>> {
    match dumped.as_array()?.as_slice() {
        [Json::String(tag), Json::Array(pairs)] if tag == "array" => Some(pairs),
        _ => None,
    }
}
