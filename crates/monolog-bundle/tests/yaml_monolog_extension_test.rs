//! `YamlMonologExtensionTest`: the tests of
//! `FixtureMonologExtensionTestCase` on the YAML fixtures, read from the
//! upstream checkout with `YamlFileLoader` (skipped when `upstream/` is
//! not fetched). `XmlMonologExtensionTest` is skipped upstream on
//! Symfony 8 (no `XmlFileLoader`), and is not ported.
//!
//! Upstream: symfony/monolog-bundle tests/DependencyInjection/FixtureMonologExtensionTestCase.php

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_dependency_injection::{ContainerBuilder, Definition, Reference};

use crate::dependency_injection_test_case::{
    assert_dic_constructor_arguments, assert_dic_definition_class,
    assert_dic_definition_method_call_at, assert_equals, loose_eq,
};
use crate::dump::value;
use crate::extension_recorded::{installed, upstream_tests, yaml_container, yaml_container_with};
use crate::monolog_extension_test::with_mongodb;

/// `getContainer($fixture)`, or `None` when `upstream/` is not fetched.
fn get_container(fixture: &str) -> Option<ContainerBuilder> {
    installed();
    let Some(tests) = upstream_tests() else {
        eprintln!("skipped: upstream/symfony/monolog-bundle is not fetched");
        return None;
    };
    Some(yaml_container(&tests, fixture).unwrap())
}

fn reference(id: &str) -> Value {
    Value::from(Reference::new(id))
}

fn definition(container: &ContainerBuilder, id: &str) -> Definition {
    container.get_definition(id).unwrap()
}

fn error_level_activation(level: &str) -> Definition {
    Definition::new(
        Some("Monolog\\Handler\\FingersCrossed\\ErrorLevelActivationStrategy"),
        php_array![level],
    )
}

/// `assertCount($count, $logger->getMethodCalls())`, its first call
/// `useMicrosecondTimestamps`, then the `pushHandler` calls in order.
fn assert_logger_calls(container: &ContainerBuilder, handlers: &[&str]) {
    let logger = definition(container, "monolog.logger");
    assert_eq!(handlers.len() + 1, logger.method_calls().len());
    for (pos, id) in (1..).zip(handlers) {
        assert_dic_definition_method_call_at(
            pos,
            &logger,
            "pushHandler",
            Some(php_array![reference(id)]),
        );
    }
    assert_dic_definition_method_call_at(
        0,
        &logger,
        "useMicrosecondTimestamps",
        Some(php_array!["%monolog.use_microseconds%"]),
    );
}

#[test]
fn testLoadWithSeveralHandlers() {
    let activation = error_level_activation("ERROR");
    let Some(container) = get_container("multiple_handlers") else {
        return;
    };

    assert!(container.has_definition("monolog.logger"));
    assert!(container.has_definition("monolog.handler.custom"));
    assert!(container.has_definition("monolog.handler.main"));
    assert!(container.has_definition("monolog.handler.nested"));

    assert_logger_calls(
        &container,
        &[
            "monolog.handler.filtered",
            "monolog.handler.main",
            "monolog.handler.custom",
        ],
    );

    let handler = definition(&container, "monolog.handler.custom");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\StreamHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array!["/tmp/symfony.log", "ERROR", false, 0o666_i64, false],
    );

    let handler = definition(&container, "monolog.handler.main");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\FingersCrossedHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array![
            reference("monolog.handler.nested"),
            activation,
            0,
            true,
            true,
            "NOTICE"
        ],
    );

    let handler = definition(&container, "monolog.handler.filtered");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\FilterHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array![
            reference("monolog.handler.nested2"),
            php_array!["WARNING", "ERROR"],
            "EMERGENCY",
            true
        ],
    );
}

#[test]
fn testLoadWithOverwriting() {
    let activation = error_level_activation("ERROR");
    let Some(container) = get_container("overwriting") else {
        return;
    };

    assert!(container.has_definition("monolog.logger"));
    assert!(container.has_definition("monolog.handler.custom"));
    assert!(container.has_definition("monolog.handler.main"));
    assert!(container.has_definition("monolog.handler.nested"));

    assert_logger_calls(
        &container,
        &["monolog.handler.main", "monolog.handler.custom"],
    );

    let handler = definition(&container, "monolog.handler.custom");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\StreamHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array!["/tmp/symfony.log", "WARNING", true, Value::Null, false],
    );

    let handler = definition(&container, "monolog.handler.main");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\FingersCrossedHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array![
            reference("monolog.handler.nested"),
            activation,
            0,
            true,
            true,
            Value::Null
        ],
    );
}

#[test]
fn testLoadWithNewAtEnd() {
    let Some(container) = get_container("new_at_end") else {
        return;
    };

    assert!(container.has_definition("monolog.logger"));
    assert!(container.has_definition("monolog.handler.custom"));
    assert!(container.has_definition("monolog.handler.main"));
    assert!(container.has_definition("monolog.handler.nested"));
    assert!(container.has_definition("monolog.handler.new"));

    assert_logger_calls(
        &container,
        &[
            "monolog.handler.new",
            "monolog.handler.main",
            "monolog.handler.custom",
        ],
    );

    let handler = definition(&container, "monolog.handler.new");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\StreamHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array!["/tmp/monolog.log", "ERROR", true, Value::Null, false],
    );
}

#[test]
fn testLoadWithNewAndPriority() {
    let Some(container) = get_container("new_and_priority") else {
        return;
    };

    assert!(container.has_definition("monolog.logger"));
    assert!(container.has_definition("monolog.handler.custom"));
    assert!(container.has_definition("monolog.handler.main"));
    assert!(container.has_definition("monolog.handler.nested"));
    assert!(container.has_definition("monolog.handler.first"));
    assert!(container.has_definition("monolog.handler.last"));

    assert_logger_calls(
        &container,
        &[
            "monolog.handler.last",
            "monolog.handler.main",
            "monolog.handler.custom",
            "monolog.handler.first",
        ],
    );

    let handler = definition(&container, "monolog.handler.main");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\BufferHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array![reference("monolog.handler.nested"), 0, "INFO", true, false],
    );

    let handler = definition(&container, "monolog.handler.first");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\RotatingFileHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array!["/tmp/monolog.log", 0, "ERROR", true, Value::Null, false],
    );

    let handler = definition(&container, "monolog.handler.last");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\StreamHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array!["/tmp/last.log", "ERROR", true, Value::Null, false],
    );
}

#[test]
fn testHandlersWithChannels() {
    let Some(container) = get_container("handlers_with_channels") else {
        return;
    };

    assert_equals(
        &Value::Array(php_array![
            "monolog.handler.custom" => php_array!["type" => "inclusive", "elements" => php_array!["foo"]],
            "monolog.handler.main" => php_array!["type" => "exclusive", "elements" => php_array!["foo", "bar"]],
            "monolog.handler.extra" => Value::Null,
            "monolog.handler.more" => php_array!["type" => "inclusive", "elements" => php_array!["security", "doctrine"]],
        ]),
        &container
            .get_parameter("monolog.handlers_to_channels")
            .unwrap(),
        "",
    );
}

#[test]
fn testServerLog() {
    let Some(container) = get_container("server_log") else {
        return;
    };

    assert_equals(
        &Value::Array(php_array!["0:9911", "DEBUG", true]),
        &Value::Array(definition(&container, "monolog.handler.server_log").arguments()),
        "",
    );
}

#[test]
fn testChannelParametersResolved() {
    let Some(container) = get_container("parameterized_handlers") else {
        return;
    };

    assert_equals(
        &Value::Array(php_array![
            "monolog.handler.custom" => php_array!["type" => "inclusive", "elements" => php_array!["some_channel"]],
        ]),
        &container
            .get_parameter("monolog.handlers_to_channels")
            .unwrap(),
        "",
    );
}

/// `assertContainsEquals(['pushProcessor', [new Reference(...)]],
/// $methodCalls)`.
fn has_psr_processor_call(handler: &Definition) -> bool {
    let call = php_array![
        "pushProcessor",
        php_array![reference("monolog.processor.psr_log_message")]
    ];
    handler
        .method_calls()
        .values()
        .any(|c| loose_eq(&value(&Value::Array(call.clone())), &value(c)))
}

#[test]
fn testPsr3MessageProcessingEnabled() {
    let Some(container) = get_container("parameterized_handlers") else {
        return;
    };

    let logger = definition(&container, "monolog.handler.custom");

    assert!(
        has_psr_processor_call(&logger),
        "The PSR-3 processor should be enabled"
    );
}

#[test]
fn testPsr3MessageProcessingDisabledOnNullHandler() {
    let Some(container) = get_container("process_psr_3_messages_null") else {
        return;
    };

    let logger = definition(&container, "monolog.handler.custom");

    assert!(
        !has_psr_processor_call(&logger),
        "The PSR-3 processor should not be enabled"
    );
}

#[test]
fn testHandlersV2() {
    let Some(container) = get_container("handlers") else {
        return;
    };

    assert!(container.has_definition("monolog.handler.noop"));
    assert_eq!(
        Some("Monolog\\Handler\\NoopHandler"),
        definition(&container, "monolog.handler.noop")
            .class()
            .as_deref()
    );
    assert!(
        Value::Array(php_array!["DEBUG", true]).identical(&Value::Array(
            definition(&container, "monolog.handler.noop").arguments()
        ))
    );
}

#[test]
fn testPsr3MessageProcessingDisabled() {
    let Some(container) = get_container("process_psr_3_messages_disabled") else {
        return;
    };

    let logger = definition(&container, "monolog.handler.custom");

    assert!(
        !has_psr_processor_call(&logger),
        "The PSR-3 processor should not be enabled"
    );
}

#[test]
fn testPsrLogMessageProcessorHasConstructorArguments() {
    let Some(container) = get_container("process_psr_3_messages_with_arguments") else {
        return;
    };

    let arguments = php_array!["Y", false];
    let processors = [
        (
            "monolog.processor.psr_log_message".to_owned(),
            "without_arguments",
            PhpArray::new(),
        ),
        (
            format!(
                "monolog.processor.psr_log_message.{}",
                ContainerBuilder::hash(&Value::Array(arguments.clone()))
            ),
            "with_arguments",
            arguments,
        ),
    ];
    for (processor_id, name, arguments) in processors {
        assert!(container.has_definition(&processor_id));
        let processor = definition(&container, &processor_id);
        assert_dic_constructor_arguments(&processor, arguments);

        let handler_id = format!("monolog.handler.{name}");
        assert!(container.has_definition(&handler_id));
        let handler = definition(&container, &handler_id);
        assert_dic_definition_method_call_at(
            0,
            &handler,
            "pushProcessor",
            Some(php_array![reference(&processor_id)]),
        );
    }
}

#[test]
fn testNativeMailer() {
    let Some(container) = get_container("native_mailer") else {
        return;
    };

    let logger = definition(&container, "monolog.handler.mailer");
    let method_calls = logger.method_calls();

    assert_eq!(3, method_calls.len());
    assert!(
        Value::Array(php_array![
            "addHeader",
            php_array![php_array!["Foo: bar", "Baz: inga"]]
        ])
        .identical(method_calls.get(&1.into()).unwrap())
    );
    assert!(
        Value::Array(php_array![
            "addParameter",
            php_array![php_array!["--foo bar", "--baz inga"]]
        ])
        .identical(method_calls.get(&2.into()).unwrap())
    );
}

#[test]
fn testTypeNull() {
    let Some(container) = get_container("type_null") else {
        return;
    };

    let logger = definition(&container, "monolog.handler.null_handler");

    assert_eq!(
        Some("Monolog\\Handler\\NullHandler"),
        logger.class().as_deref()
    );
    assert!(Value::from("DEBUG").identical(&logger.argument(0).unwrap()));
}

#[test]
fn testEnabledHandleOption() {
    let Some(container) = get_container("enabled_handlers") else {
        return;
    };

    assert!(container.has_definition("monolog.handler.default"));
    assert!(container.has_definition("monolog.handler.enabled"));
    assert!(!container.has_definition("monolog.handler.disabled"));
}

/// Skipped upstream when mongodb/mongodb is not installed; here on a
/// registry with `MongoDB\Client`.
#[test]
fn testMongoDB() {
    installed();
    let Some(tests) = upstream_tests() else {
        return;
    };
    let container = yaml_container_with(&tests, "mongodb", |c| {
        with_mongodb(c);
    })
    .unwrap();

    assert!(container.has_definition("monolog.handler.mongodb"));
    let handler = definition(&container, "monolog.handler.mongodb");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\MongoDBHandler");
    let client = handler.argument(0).unwrap();
    let client_definition = Definition::from_value(&client).expect("a Definition");
    assert_dic_definition_class(&client_definition, "MongoDB\\Client");
    assert_dic_constructor_arguments(
        &client_definition,
        php_array![
            "mongodb://localhost:27018",
            php_array!["appname" => "monolog-bundle", "username" => "username", "password" => "password"]
        ],
    );
    assert_dic_constructor_arguments(&handler, php_array![client, "db", "coll", "DEBUG", true]);
}
