//! `MonologExtensionTest`, on the recorded class registry (see
//! `extension_recorded`): an install without mongodb/mongodb, so
//! `testMongoDB` runs on a registry that adds `MongoDB\Client`, as an
//! install with the package would.
//!
//! Upstream: symfony/monolog-bundle tests/DependencyInjection/MonologExtensionTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the container's class registry is shared as an Arc"
)]

use std::sync::Arc;

use monolog::handler::SyslogUdpHandler;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_rustfony_monolog_bundle::dependency_injection::MonologExtension;
use php2rs_rustfony_monolog_bundle::dependency_injection::compiler::{
    AddHandlersToManagerPass, LoggerChannelPass,
};
use rstest::{fixture, rstest};
use symfony_dependency_injection::argument::IteratorArgument;
use symfony_dependency_injection::class_metadata::ClassMetadata;
use symfony_dependency_injection::compiler::{Pass, PassType};
use symfony_dependency_injection::extension::ExtensionInterface;
use symfony_dependency_injection::{
    ContainerBuilder, Definition, Error, InvalidBehavior, Reference,
};

use crate::dependency_injection_test_case::{
    assert_dic_constructor_arguments, assert_dic_definition_class,
    assert_dic_definition_method_call_at, assert_equals,
};
use crate::extension_recorded::{CLASSES, add_test_passes, installed};

const FORMATTER_CONFIGURATOR: &str =
    "Symfony\\Bundle\\MonologBundle\\DependencyInjection\\FormatterConfigurator";
const PROCESSOR_FIXTURES: &str =
    "Symfony\\Bundle\\MonologBundle\\Tests\\DependencyInjection\\Fixtures\\AsMonologProcessor";
const FIXTURES: &str = "Symfony\\Bundle\\MonologBundle\\Tests\\DependencyInjection\\Fixtures";
const INVALID_CONFIGURATION: &str =
    "Symfony\\Component\\Config\\Definition\\Exception\\InvalidConfigurationException";

/// The tree's `docUrl()` asks Composer for the bridge's version.
#[fixture]
fn installed_versions() {
    installed();
}

/// A container on the recorded classes.
fn new_container() -> ContainerBuilder {
    let mut container = ContainerBuilder::new();
    container.set_class_registry(CLASSES.clone());
    container
}

/// `getContainer($config, $thirdPartyDefinitions)`.
fn get_container(
    config: &[Value],
    third_party_definitions: &[(&str, Definition)],
) -> ContainerBuilder {
    try_get_container(config, third_party_definitions).unwrap()
}

fn try_get_container(
    config: &[Value],
    third_party_definitions: &[(&str, Definition)],
) -> Result<ContainerBuilder, Error> {
    let mut container = new_container();
    for (id, definition) in third_party_definitions {
        container.set_definition(id, definition.clone())?;
    }

    add_test_passes(&mut container);

    let loader = MonologExtension::new();
    loader.load(config, &mut container)?;
    container.compile(false)?;

    Ok(container)
}

/// `[['handlers' => $handlers]]`.
fn handlers(handlers: PhpArray) -> Vec<Value> {
    vec![Value::Array(php_array!["handlers" => handlers])]
}

fn reference(id: &str) -> Value {
    Value::from(Reference::new(id))
}

fn definition(container: &ContainerBuilder, id: &str) -> Definition {
    container.get_definition(id).unwrap()
}

/// The logger's first call, and its `pushHandler($id)` second.
fn assert_logger_pushes(container: &ContainerBuilder, handler_id: &str) {
    let logger = definition(container, "monolog.logger");
    assert_dic_definition_method_call_at(
        0,
        &logger,
        "useMicrosecondTimestamps",
        Some(php_array!["%monolog.use_microseconds%"]),
    );
    assert_dic_definition_method_call_at(
        1,
        &logger,
        "pushHandler",
        Some(php_array![reference(handler_id)]),
    );
}

#[rstest]
fn testLoadWithDefault(_installed_versions: ()) {
    let container = get_container(
        &handlers(php_array!["main" => php_array!["type" => "stream"]]),
        &[],
    );

    assert!(container.has_definition("monolog.logger"));
    assert!(container.has_definition("monolog.handler.main"));

    assert_logger_pushes(&container, "monolog.handler.main");

    let handler = definition(&container, "monolog.handler.main");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\StreamHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array![
            "%kernel.logs_dir%/%kernel.environment%.log",
            "DEBUG",
            true,
            Value::Null,
            false
        ],
    );
    assert_dic_definition_method_call_at(
        0,
        &handler,
        "pushProcessor",
        Some(php_array![reference("monolog.processor.psr_log_message")]),
    );
}

#[rstest]
fn testLoadWithCustomValues(_installed_versions: ()) {
    let container = get_container(
        &handlers(php_array![
            "custom" => php_array!["type" => "stream", "path" => "/tmp/symfony.log", "bubble" => false, "level" => "ERROR", "file_permission" => "0666", "use_locking" => true],
        ]),
        &[],
    );
    assert!(container.has_definition("monolog.logger"));
    assert!(container.has_definition("monolog.handler.custom"));

    assert_logger_pushes(&container, "monolog.handler.custom");

    let handler = definition(&container, "monolog.handler.custom");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\StreamHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array!["/tmp/symfony.log", "ERROR", false, 0o666_i64, true],
    );
}

#[rstest]
fn testLoadWithTimezone(_installed_versions: ()) {
    let container = get_container(
        &[Value::Array(php_array![
            "timezone" => "Europe/Paris",
            "handlers" => php_array!["main" => php_array!["type" => "stream"]],
        ])],
        &[],
    );

    // the timezone is set on the logger prototype, so every logger (the
    // "app" logger and the channel loggers) inherits it through its constructor
    let prototype = definition(&container, "monolog.logger_prototype");
    assert_equals(
        &Value::from(Definition::new(
            Some("DateTimeZone"),
            php_array!["Europe/Paris"],
        )),
        &prototype.argument(3).unwrap(),
        "",
    );
}

#[rstest]
fn testLoadWithoutTimezoneDoesNotSetTimezone(_installed_versions: ()) {
    let container = get_container(
        &handlers(php_array!["main" => php_array!["type" => "stream"]]),
        &[],
    );

    let prototype = definition(&container, "monolog.logger_prototype");
    assert!(prototype.arguments().get(&3.into()).is_none());
}

#[rstest]
fn testLoadWithNestedHandler(_installed_versions: ()) {
    let container = get_container(
        &handlers(php_array![
            "custom" => php_array!["type" => "stream", "path" => "/tmp/symfony.log", "bubble" => false, "level" => "ERROR", "file_permission" => "0666"],
            "nested" => php_array!["type" => "stream", "path" => "/tmp/symfony.log", "bubble" => false, "level" => "ERROR", "file_permission" => "0666", "nested" => true],
        ]),
        &[],
    );
    assert!(container.has_definition("monolog.logger"));
    assert!(container.has_definition("monolog.handler.custom"));
    assert!(container.has_definition("monolog.handler.nested"));

    // Nested handler must not be pushed to logger
    assert_logger_pushes(&container, "monolog.handler.custom");

    let handler = definition(&container, "monolog.handler.custom");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\StreamHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array!["/tmp/symfony.log", "ERROR", false, 0o666_i64, false],
    );
}

#[rstest]
fn testAllHandlersAreTaggedForClosing(_installed_versions: ()) {
    let mut container = get_container(
        &handlers(php_array![
            "custom" => php_array!["type" => "stream", "path" => "/tmp/symfony.log", "bubble" => false, "level" => "ERROR", "file_permission" => "0666"],
            "nested" => php_array!["type" => "stream", "path" => "/tmp/symfony.log", "bubble" => false, "level" => "ERROR", "file_permission" => "0666", "nested" => true],
        ]),
        &[],
    );
    let tagged_handlers = container
        .find_tagged_service_ids("monolog.handler", false)
        .unwrap();

    // Both top-level and nested handlers are tagged, as nested handlers hold resources
    // that must be released on shutdown even though their wrapper handles the reset.
    assert_eq!(2, tagged_handlers.len());
    assert!(tagged_handlers.contains_key("monolog.handler.custom"));
    assert!(tagged_handlers.contains_key("monolog.handler.nested"));
}

#[rstest]
fn testHandlerLifecycleManagerReceivesWeakReferencesToAllHandlers(_installed_versions: ()) {
    let mut container = new_container();
    container
        .add_compiler_pass(
            Pass::new(LoggerChannelPass::new()),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();
    container
        .add_compiler_pass(
            Pass::new(AddHandlersToManagerPass::new()),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();
    MonologExtension::new()
        .load(
            &handlers(php_array![
                "main" => php_array!["type" => "stream", "path" => "/tmp/symfony.log"],
                "other" => php_array!["type" => "stream", "path" => "/tmp/other.log"],
            ]),
            &mut container,
        )
        .unwrap();
    container.compile(false).unwrap();

    assert!(container.has_definition("monolog.handler_lifecycle_manager"));

    let arguments = definition(&container, "monolog.handler_lifecycle_manager").arguments();
    assert_eq!(1, arguments.len());

    let iterator = IteratorArgument::from_value(arguments.get(&0.into()).unwrap())
        .expect("an IteratorArgument");

    let references = iterator.values();
    assert_eq!(2, references.len());

    // Weak references so only handlers already instantiated are closed at shutdown.
    for reference in references.values() {
        let reference = Reference::from_value(reference).expect("a Reference");
        assert_eq!(
            InvalidBehavior::IgnoreUninitialized,
            reference.invalid_behavior()
        );
    }
}

#[rstest]
fn testLoadWithGroupHandlerAndDisabledMember(_installed_versions: ()) {
    let container = get_container(
        &handlers(php_array![
            "main" => php_array!["type" => "group", "members" => php_array!["enabled_member", "disabled_member"]],
            "enabled_member" => php_array!["type" => "stream", "path" => "/tmp/symfony.log"],
            "disabled_member" => php_array!["type" => "stream", "path" => "/tmp/symfony.log", "enabled" => false],
        ]),
        &[],
    );

    assert!(container.has_definition("monolog.handler.main"));
    assert!(container.has_definition("monolog.handler.enabled_member"));
    // a disabled handler is not registered as a service...
    assert!(!container.has_definition("monolog.handler.disabled_member"));

    // ...and is therefore skipped from the group it belongs to, instead of
    // leaving a reference to a non-existent service (see issue #561)
    let handler = definition(&container, "monolog.handler.main");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\GroupHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array![
            php_array![reference("monolog.handler.enabled_member")],
            true
        ],
    );
}

#[rstest]
#[case::service(false)]
#[case::nested_service(true)]
fn testLoadWithServiceHandler(_installed_versions: (), #[case] nested: bool) {
    let mut custom = php_array!["type" => "service", "id" => "some.service.id"];
    if nested {
        custom.insert("nested", Value::Bool(true));
    }
    let container = get_container(
        &handlers(php_array!["custom" => custom]),
        &[(
            "some.service.id",
            Definition::new(Some("stdClass"), php_array!["foo", false]),
        )],
    );

    assert!(container.has_definition("monolog.logger"));
    assert!(container.has_alias("monolog.handler.custom"));

    let logger = definition(&container, "monolog.logger");
    if nested {
        // Nested service handler must not be pushed to logger
        assert_eq!(1, logger.method_calls().len());
        assert_dic_definition_method_call_at(
            0,
            &logger,
            "useMicrosecondTimestamps",
            Some(php_array!["%monolog.use_microseconds%"]),
        );
    } else {
        // Custom service handler must be pushed to logger
        assert_logger_pushes(&container, "monolog.handler.custom");
    }

    let handler = container.find_definition("monolog.handler.custom").unwrap();
    assert_dic_definition_class(&handler, "stdClass");
    assert_dic_constructor_arguments(&handler, php_array!["foo", false]);
}

/// `testExceptionWhen...`: `load()` on a new container throws.
#[rstest]
#[case::invalid_handler("main", php_array!["type" => "invalid_handler"], "InvalidArgumentException")]
#[case::fingerscrossed_without_handler("main", php_array!["type" => "fingers_crossed"], INVALID_CONFIGURATION)]
#[case::filter_without_handler("main", php_array!["type" => "filter"], INVALID_CONFIGURATION)]
#[case::buffer_without_handler("main", php_array!["type" => "buffer"], INVALID_CONFIGURATION)]
#[case::gelf_without_publisher("gelf", php_array!["type" => "gelf"], INVALID_CONFIGURATION)]
#[case::gelf_without_publisher_hostname("gelf", php_array!["type" => "gelf", "publisher" => PhpArray::new()], INVALID_CONFIGURATION)]
#[case::service_without_id("main", php_array!["type" => "service"], INVALID_CONFIGURATION)]
#[case::debug_name("debug", php_array!["type" => "stream"], INVALID_CONFIGURATION)]
fn testExceptionWhen(
    _installed_versions: (),
    #[case] name: &str,
    #[case] handler: PhpArray,
    #[case] exception: &str,
) {
    let mut container = new_container();
    let loader = MonologExtension::new();

    let error = loader
        .load(&handlers(php_array![name => handler]), &mut container)
        .unwrap_err();
    assert!(
        error.instance_of(exception),
        "{}: {}",
        error.class(),
        error.message()
    );
}

#[rstest]
fn testSyslogHandlerWithLogopts(_installed_versions: ()) {
    // \LOG_CONS
    let log_cons = 2;
    let container = get_container(
        &handlers(php_array!["main" => php_array!["type" => "syslog", "logopts" => log_cons]]),
        &[],
    );

    assert!(container.has_definition("monolog.logger"));
    assert!(container.has_definition("monolog.handler.main"));

    assert_logger_pushes(&container, "monolog.handler.main");

    let handler = definition(&container, "monolog.handler.main");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\SyslogHandler");
    assert_dic_constructor_arguments(&handler, php_array!["php", "user", "DEBUG", true, log_cons]);
}

#[rstest]
fn testSyslogUdpHandler(_installed_versions: ()) {
    let container = get_container(
        &handlers(php_array![
            "syslogudp" => php_array![
                "type" => "syslogudp",
                "host" => "127.0.0.1",
                "port" => 514,
                "facility" => "USER",
                "level" => "ERROR",
                "ident" => Value::Null,
                "rfc" => SyslogUdpHandler::RFC5424,
            ],
        ]),
        &[],
    );

    let handler = definition(&container, "monolog.handler.syslogudp");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\SyslogUdpHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array![
            "127.0.0.1",
            514,
            "USER",
            "ERROR",
            true,
            "php",
            SyslogUdpHandler::RFC5424
        ],
    );
}

#[rstest]
fn testRollbarHandlerCreatesNotifier(_installed_versions: ()) {
    let container = get_container(
        &handlers(php_array!["main" => php_array!["type" => "rollbar", "token" => "MY_TOKEN"]]),
        &[],
    );

    assert!(container.has_definition("monolog.logger"));
    assert!(container.has_definition("monolog.handler.main"));

    assert_logger_pushes(&container, "monolog.handler.main");

    let handler = definition(&container, "monolog.handler.main");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\RollbarHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array![
            reference("monolog.rollbar.notifier.1c8e6a67728dff6a209f828427128dd8b3c2b746"),
            "DEBUG",
            true
        ],
    );
}

#[rstest]
fn testRollbarHandlerReusesNotifier(_installed_versions: ()) {
    let container = get_container(
        &handlers(php_array!["main" => php_array!["type" => "rollbar", "id" => "my_rollbar_id"]]),
        &[(
            "my_rollbar_id",
            Definition::new(Some("Monolog\\Handler\\RollbarHandler"), PhpArray::new()),
        )],
    );

    assert!(container.has_definition("monolog.logger"));
    assert!(container.has_definition("monolog.handler.main"));

    assert_logger_pushes(&container, "monolog.handler.main");

    let handler = definition(&container, "monolog.handler.main");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\RollbarHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array![reference("my_rollbar_id"), "DEBUG", true],
    );
}

#[rstest]
fn testSocketHandler(_installed_versions: ()) {
    let error = try_get_container(
        &handlers(php_array!["socket" => php_array!["type" => "socket"]]),
        &[],
    )
    .unwrap_err();
    assert!(error.instance_of(INVALID_CONFIGURATION));
    assert!(error.message().contains("connection_string"));

    let container = get_container(
        &handlers(php_array!["socket" => php_array![
            "type" => "socket", "timeout" => 1, "persistent" => true,
            "connection_string" => "localhost:50505", "connection_timeout" => "0.6",
        ]]),
        &[],
    );
    assert!(container.has_definition("monolog.logger"));
    assert!(container.has_definition("monolog.handler.socket"));

    assert_logger_pushes(&container, "monolog.handler.socket");

    let handler = definition(&container, "monolog.handler.socket");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\SocketHandler");
    assert_dic_constructor_arguments(&handler, php_array!["localhost:50505", "DEBUG", true]);
    assert_dic_definition_method_call_at(
        0,
        &handler,
        "pushProcessor",
        Some(php_array![reference("monolog.processor.psr_log_message")]),
    );
    assert_dic_definition_method_call_at(1, &handler, "setTimeout", Some(php_array!["1"]));
    assert_dic_definition_method_call_at(
        2,
        &handler,
        "setConnectionTimeout",
        Some(php_array!["0.6"]),
    );
    assert_dic_definition_method_call_at(3, &handler, "setPersistent", Some(php_array![true]));
}

#[rstest]
fn testLogglyHandler(_installed_versions: ()) {
    let token = "026308d8-2b63-4225-8fe9-e01294b6e472";
    let error = try_get_container(
        &handlers(php_array!["loggly" => php_array!["type" => "loggly"]]),
        &[],
    )
    .unwrap_err();
    assert!(error.instance_of(INVALID_CONFIGURATION));
    assert!(error.message().contains("token"));

    let error = try_get_container(
        &handlers(php_array!["loggly" => php_array![
            "type" => "loggly", "token" => token, "tags" => "x, 1zone ,www.loggly.com,-us,apache$",
        ]]),
        &[],
    )
    .unwrap_err();
    assert!(error.instance_of(INVALID_CONFIGURATION));
    assert_eq!(
        "The following Loggly tags are invalid: \"-us\", \"apache$\".",
        error.message()
    );

    let container = get_container(
        &handlers(php_array!["loggly" => php_array!["type" => "loggly", "token" => token]]),
        &[],
    );
    assert!(container.has_definition("monolog.logger"));
    assert!(container.has_definition("monolog.handler.loggly"));

    assert_logger_pushes(&container, "monolog.handler.loggly");
    let handler = definition(&container, "monolog.handler.loggly");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\LogglyHandler");
    assert_dic_constructor_arguments(&handler, php_array![token, "DEBUG", true]);
    assert_dic_definition_method_call_at(
        0,
        &handler,
        "pushProcessor",
        Some(php_array![reference("monolog.processor.psr_log_message")]),
    );

    let container = get_container(
        &handlers(php_array!["loggly" => php_array![
            "type" => "loggly", "token" => token, "tags" => php_array![" ", "foo", "", "bar"],
        ]]),
        &[],
    );
    let handler = definition(&container, "monolog.handler.loggly");
    assert_dic_definition_method_call_at(
        0,
        &handler,
        "pushProcessor",
        Some(php_array![reference("monolog.processor.psr_log_message")]),
    );
    assert_dic_definition_method_call_at(1, &handler, "setTag", Some(php_array!["foo,bar"]));
}

#[rstest]
fn testFingersCrossedHandlerWhenExcludedHttpCodesAreSpecified(_installed_versions: ()) {
    let activation = Definition::new(
        Some("Monolog\\Handler\\FingersCrossed\\ErrorLevelActivationStrategy"),
        php_array!["WARNING"],
    );

    let container = get_container(
        &handlers(php_array![
            "main" => php_array![
                "type" => "fingers_crossed",
                "handler" => "nested",
                "excluded_http_codes" => php_array![403, 404, php_array![405 => php_array!["^/foo", "^/bar"]]],
            ],
            "nested" => php_array!["type" => "stream", "path" => "/tmp/symfony.log"],
        ]),
        &[(
            "request_stack",
            Definition::new(
                Some("Symfony\\Component\\HttpFoundation\\RequestStack"),
                PhpArray::new(),
            ),
        )],
    );

    assert!(container.has_definition("monolog.logger"));
    assert!(container.has_definition("monolog.handler.main"));
    assert!(container.has_definition("monolog.handler.nested"));
    assert!(container.has_definition("monolog.handler.main.http_code_strategy"));

    assert_logger_pushes(&container, "monolog.handler.main");

    let strategy = definition(&container, "monolog.handler.main.http_code_strategy");
    assert_dic_definition_class(
        &strategy,
        "Symfony\\Bridge\\Monolog\\Handler\\FingersCrossed\\HttpCodeActivationStrategy",
    );
    assert_dic_constructor_arguments(
        &strategy,
        php_array![
            reference("request_stack"),
            php_array![
                php_array!["code" => 403, "urls" => PhpArray::new()],
                php_array!["code" => 404, "urls" => PhpArray::new()],
                php_array!["code" => 405, "urls" => php_array!["^/foo", "^/bar"]],
            ],
            activation,
        ],
    );

    let handler = definition(&container, "monolog.handler.main");
    assert_dic_definition_class(&handler, "Monolog\\Handler\\FingersCrossedHandler");
    assert_dic_constructor_arguments(
        &handler,
        php_array![
            reference("monolog.handler.nested"),
            reference("monolog.handler.main.http_code_strategy"),
            0,
            true,
            true,
            Value::Null
        ],
    );
}

/// `provideLoglevelParameterConfig()`.
#[rstest]
#[case::browser_console_with_parameter_level(
    php_array!["%log_level%" => "info"],
    php_array!["type" => "browser_console", "level" => "%log_level%"],
    "Monolog\\Handler\\BrowserConsoleHandler",
    php_array!["%log_level%", true],
)]
#[case::browser_console_with_envvar_level(
    php_array!["%env(LOG_LEVEL)%" => "info"],
    php_array!["type" => "browser_console", "level" => "%env(LOG_LEVEL)%"],
    "Monolog\\Handler\\BrowserConsoleHandler",
    php_array!["%env(LOG_LEVEL)%", true],
)]
#[case::stream_with_envvar_level_null_or_tilde_in_yaml_config(
    php_array!["%env(LOG_LEVEL)%" => Value::Null],
    php_array!["type" => "stream", "level" => "%env(LOG_LEVEL)%"],
    "Monolog\\Handler\\StreamHandler",
    php_array!["%kernel.logs_dir%/%kernel.environment%.log", "%env(LOG_LEVEL)%", true, Value::Null, false],
)]
#[case::stream_with_envvar_level(
    php_array!["%env(LOG_LEVEL)%" => "400"],
    php_array!["type" => "stream", "level" => "%env(LOG_LEVEL)%"],
    "Monolog\\Handler\\StreamHandler",
    php_array!["%kernel.logs_dir%/%kernel.environment%.log", "%env(LOG_LEVEL)%", true, Value::Null, false],
)]
#[case::stream_with_envvar_and_fallback_parameter(
    php_array!["%env(LOG_LEVEL)%" => "500", "%log_level%" => "%env(LOG_LEVEL)%"],
    php_array!["type" => "stream", "level" => "%log_level%"],
    "Monolog\\Handler\\StreamHandler",
    php_array!["%kernel.logs_dir%/%kernel.environment%.log", "%log_level%", true, Value::Null, false],
)]
fn testLogLevelfromParameter(
    _installed_versions: (),
    #[case] parameters: PhpArray,
    #[case] config: PhpArray,
    #[case] expected_class: &str,
    #[case] expected_args: PhpArray,
) {
    let mut container = new_container();
    for (name, value) in parameters.iter() {
        container
            .set_parameter(&String::from_utf8_lossy(&name.bytes()), value.clone())
            .unwrap();
    }
    let loader = MonologExtension::new();
    loader
        .load(&handlers(php_array!["main" => config]), &mut container)
        .unwrap();

    let definition = definition(&container, "monolog.handler.main");
    assert_dic_definition_class(&definition, expected_class);
    assert_dic_constructor_arguments(&definition, expected_args);
}

#[rstest]
fn testProcessorAutoConfiguration(_installed_versions: ()) {
    let service = Definition::new(Some("Monolog\\Processor\\UidProcessor"), PhpArray::new());
    service.set_autoconfigured(true);
    let container = get_container(&[], &[("processor.uid", service)]);
    assert!(container.has_definition("processor.uid"));
    let processor = definition(&container, "processor.uid");
    let tags = processor.tags();
    let reset = tags
        .get(&"kernel.reset".into())
        .and_then(Value::as_array)
        .expect("kernel.reset");
    assert_eq!(1, reset.len());
    let first = reset
        .get(&0.into())
        .and_then(Value::as_array)
        .expect("an array");
    assert_equals(
        &Value::from("reset"),
        first.get(&"method".into()).expect("method"),
        "",
    );
}

/// A definition of `$class`, autoconfigured.
fn autoconfigured(class: &str) -> Definition {
    let definition = Definition::new(Some(class), PhpArray::new());
    definition.set_autoconfigured(true);
    definition
}

#[rstest]
fn testAsMonologProcessorAutoconfigurationRedeclareMethod(_installed_versions: ()) {
    let class = format!("{PROCESSOR_FIXTURES}\\RedeclareMethodProcessor");
    let error = try_get_container(&[], &[(class.as_str(), autoconfigured(&class))]).unwrap_err();

    assert!(error.instance_of("LogicException"));
    assert_eq!(
        "AsMonologProcessor attribute cannot declare a method on \"Symfony\\Bundle\\MonologBundle\\Tests\\DependencyInjection\\Fixtures\\AsMonologProcessor\\RedeclareMethodProcessor::__invoke()\".",
        error.message()
    );
}

#[rstest]
fn testAsMonologProcessorAutoconfigurationWithPriority(_installed_versions: ()) {
    let class = format!("{PROCESSOR_FIXTURES}\\FooProcessorWithPriority");
    let container = get_container(&[], &[(class.as_str(), autoconfigured(&class))]);

    assert!(
        Value::Array(php_array![
            php_array![
                "channel" => Value::Null,
                "handler" => "foo_handler",
                "method" => Value::Null,
                "priority" => Value::Null,
            ],
            php_array![
                "channel" => "ccc_channel",
                "handler" => Value::Null,
                "method" => "__invoke",
                "priority" => 10,
            ],
        ])
        .identical(&Value::Array(
            definition(&container, &class).tag("monolog.processor")
        ))
    );
}

#[rstest]
fn testWithLoggerChannelAutoconfiguration(_installed_versions: ()) {
    let class = format!("{FIXTURES}\\ServiceWithChannel");
    let container = get_container(&[], &[(class.as_str(), autoconfigured(&class))]);

    assert!(
        Value::Array(php_array![php_array!["channel" => "fixture"]]).identical(&Value::Array(
            definition(&container, &class).tag("monolog.logger")
        ))
    );
}

#[rstest]
fn testWithLoggerChannelAutoconfigurationOnArgument(_installed_versions: ()) {
    let class = format!("{FIXTURES}\\ServiceWithChannelOnArgument");
    let container = get_container(&[], &[(class.as_str(), autoconfigured(&class))]);

    assert!(
        Value::Array(php_array![
            php_array!["channel" => "fixture", "argument" => "logger"],
            php_array!["channel" => "fixture_bis", "argument" => "otherLogger"],
        ])
        .identical(&Value::Array(
            definition(&container, &class).tag("monolog.logger")
        ))
    );
}

#[rstest]
fn testElasticsearchAndElasticaHandlers(_installed_versions: ()) {
    let mut container = new_container();
    container
        .set_definition(
            "elasticsearch.client",
            Definition::new(Some("Elasticsearch\\Client"), PhpArray::new()),
        )
        .unwrap();
    container
        .set_definition(
            "elastica.client",
            Definition::new(Some("Elastica\\Client"), PhpArray::new()),
        )
        .unwrap();

    let config = handlers(php_array![
        "es_handler" => php_array![
            "type" => "elastic_search",
            "elasticsearch" => php_array!["hosts" => php_array!["es:9200"]],
            "index" => "my-index",
            "document_type" => "my-type",
        ],
        "elastica_handler" => php_array![
            "type" => "elastica",
            "elasticsearch" => php_array!["hosts" => php_array!["es:9200"]],
            "index" => "my-index",
            "document_type" => "my-type",
        ],
    ]);

    let extension = MonologExtension::new();
    extension.load(&config, &mut container).unwrap();

    assert!(container.has_definition("monolog.handler.es_handler"));
    assert!(container.has_definition("monolog.handler.elastica_handler"));

    // Elasticsearch handler should receive the elasticsearch.client as first argument
    let es_handler = definition(&container, "monolog.handler.es_handler");
    assert_eq!(
        Some("Monolog\\Handler\\ElasticsearchHandler"),
        es_handler.class().as_deref()
    );
    let es_client = Definition::from_value(&es_handler.argument(0).unwrap()).expect("a Definition");
    assert!(
        es_client
            .class()
            .unwrap()
            .ends_with("Elasticsearch\\Client")
    );
    assert!(
        Value::Array(php_array!["hosts" => php_array!["es:9200"]])
            .identical(&es_client.argument(0).unwrap())
    );

    // Elastica handler should receive the elastica.client as first argument
    let elastica_handler = definition(&container, "monolog.handler.elastica_handler");
    assert_eq!(
        Some("Monolog\\Handler\\ElasticaHandler"),
        elastica_handler.class().as_deref()
    );
    let elastica_client =
        Definition::from_value(&elastica_handler.argument(0).unwrap()).expect("a Definition");
    assert_eq!(Some("Elastica\\Client"), elastica_client.class().as_deref());
    assert!(
        Value::Array(php_array!["hosts" => php_array!["es:9200"], "transport" => "Http"])
            .identical(&elastica_client.argument(0).unwrap())
    );
}

/// The recorded classes and `MongoDB\Client`: an install with
/// mongodb/mongodb.
pub fn with_mongodb(container: &mut ContainerBuilder) {
    let mut classes = (**CLASSES).clone();
    classes.add_class(ClassMetadata::class("MongoDB\\Client"));
    container.set_class_registry(Arc::new(classes));
}

#[rstest]
fn testMongoDB(_installed_versions: ()) {
    let mut container = new_container();
    with_mongodb(&mut container);
    container
        .set_definition(
            "mongodb.client",
            Definition::new(Some("MongoDB\\Client"), PhpArray::new()),
        )
        .unwrap();

    let config = handlers(php_array![
        "mongodb_with_id" => php_array![
            "type" => "mongodb",
            "mongodb" => php_array!["id" => "mongodb.client"],
        ],
        "mongodb_with_string_id" => php_array![
            "type" => "mongodb",
            "mongodb" => "mongodb.client",
        ],
        "mongodb_with_uri" => php_array![
            "type" => "mongodb",
            "mongodb" => php_array![
                "uri" => "mongodb://localhost:27018",
                "username" => "username",
                "password" => "password",
                "database" => "db",
                "collection" => "coll",
            ],
        ],
        "mongodb_with_uri_and_default_args" => php_array![
            "type" => "mongodb",
            "mongodb" => php_array!["uri" => "mongodb://localhost:27018"],
        ],
    ]);

    let extension = MonologExtension::new();
    extension.load(&config, &mut container).unwrap();

    for id in [
        "mongodb_with_id",
        "mongodb_with_string_id",
        "mongodb_with_uri",
        "mongodb_with_uri_and_default_args",
    ] {
        assert!(container.has_definition(&format!("monolog.handler.{id}")));
    }

    // A MongoDBFormatter will be applied to each handler by default
    let formatter = php_array![Definition::new(
        Some("Monolog\\Formatter\\MongoDBFormatter"),
        PhpArray::new()
    )];

    // MongoDB handler should receive the mongodb.client as first argument
    for id in ["mongodb_with_id", "mongodb_with_string_id"] {
        let handler = definition(&container, &format!("monolog.handler.{id}"));
        assert_dic_definition_class(&handler, "Monolog\\Handler\\MongoDBHandler");
        assert_dic_constructor_arguments(
            &handler,
            php_array![
                reference("mongodb.client"),
                "monolog",
                "logs",
                "DEBUG",
                true
            ],
        );
        assert_dic_definition_method_call_at(1, &handler, "setFormatter", Some(formatter.clone()));
    }

    // MongoDB handler with arguments
    let handler = definition(&container, "monolog.handler.mongodb_with_uri");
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
    assert_dic_definition_method_call_at(1, &handler, "setFormatter", Some(formatter.clone()));

    // MongoDB handler with host and default arguments
    let handler = definition(
        &container,
        "monolog.handler.mongodb_with_uri_and_default_args",
    );
    assert_dic_definition_class(&handler, "Monolog\\Handler\\MongoDBHandler");
    let client = handler.argument(0).unwrap();
    let client_definition = Definition::from_value(&client).expect("a Definition");
    assert_dic_definition_class(&client_definition, "MongoDB\\Client");
    assert_dic_constructor_arguments(
        &client_definition,
        php_array![
            "mongodb://localhost:27018",
            php_array!["appname" => "monolog-bundle"]
        ],
    );
    assert_dic_constructor_arguments(
        &handler,
        php_array![client, "monolog", "logs", "DEBUG", true],
    );
    assert_dic_definition_method_call_at(1, &handler, "setFormatter", Some(formatter));
}

/// `testBasePathOption`, `testBasePathWithIncludeStacktraces` and
/// `testIncludeStacktracesWithFormatterConfigurator`: the handler's
/// configurator is `[new Definition(FormatterConfigurator::class, [...]),
/// '__invoke']`.
#[rstest]
#[case::base_path_option(Some("/var/www/project"), None, php_array![false, "/var/www/project"])]
#[case::base_path_with_include_stacktraces(Some("/var/www/project"), Some(true), php_array![true, "/var/www/project"])]
#[case::include_stacktraces_with_formatter_configurator(None, Some(true), php_array![true, Value::Null])]
fn testFormatterConfigurator(
    _installed_versions: (),
    #[case] base_path: Option<&str>,
    #[case] include_stacktraces: Option<bool>,
    #[case] arguments: PhpArray,
) {
    let mut main = php_array!["type" => "stream", "path" => "/tmp/symfony.log"];
    if let Some(base_path) = base_path {
        main.insert("base_path", Value::from(base_path));
    }
    if let Some(include_stacktraces) = include_stacktraces {
        main.insert("include_stacktraces", Value::Bool(include_stacktraces));
    }
    let container = get_container(&handlers(php_array!["main" => main]), &[]);

    assert!(container.has_definition("monolog.handler.main"));

    let handler = definition(&container, "monolog.handler.main");
    let configurator_ref = handler.configurator();
    let configurator_ref = configurator_ref.as_array().expect("an array");
    let configurator =
        Definition::from_value(configurator_ref.get(&0.into()).unwrap()).expect("a Definition");
    assert!(Value::from("__invoke").identical(configurator_ref.get(&1.into()).unwrap()));
    assert_dic_definition_class(&configurator, FORMATTER_CONFIGURATOR);
    assert_dic_constructor_arguments(&configurator, arguments);
}
