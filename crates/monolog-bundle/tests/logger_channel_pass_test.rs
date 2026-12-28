//! Port of Symfony\Bundle\MonologBundle\Tests\DependencyInjection\Compiler\LoggerChannelPassTest.
//!
//! The test classes (`DummyService` and the others) are declared to the
//! container's class registry with their constructors (`common.rs`).
//! `testEnabledHandler` loads `MonologExtension` on the recorded class
//! registry (`extension_recorded`).
//!
//! Upstream: symfony/monolog-bundle tests/DependencyInjection/Compiler/LoggerChannelPassTest.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use php2rs_rustfony_monolog_bundle::dependency_injection::MonologExtension;
use php2rs_rustfony_monolog_bundle::dependency_injection::compiler::LoggerChannelPass;
use rstest::{fixture, rstest};
use symfony_dependency_injection::compiler::{Pass, PassType};
use symfony_dependency_injection::extension::ExtensionInterface;
use symfony_dependency_injection::{ContainerBuilder, Definition, Reference};

use crate::common::{
    LOGGER_INTERFACE, classes, definition, load_monolog, monolog_container, reference_id,
};
use crate::extension_recorded::{CLASSES, installed};

const NAMESPACE: &str = "Symfony\\Bundle\\MonologBundle\\Tests\\DependencyInjection\\Compiler";

fn class(name: &str) -> String {
    format!("{NAMESPACE}\\{name}")
}

/// `new Definition('%monolog.handler.null.class%', [100, false])`, set as
/// a service.
fn set_handler(container: &mut ContainerBuilder, id: &str) {
    let handler = Definition::new(Some("%monolog.handler.null.class%"), php_array![100, false]);
    container.set(id, Some(handler.to_value())).unwrap();
}

/// The optimization and removing passes off, `LoggerChannelPass` added,
/// compiled.
fn compile_with_pass(container: &mut ContainerBuilder) {
    let config = container.get_compiler_pass_config();
    config.set_optimization_passes(Vec::new());
    config.set_removing_passes(Vec::new());
    container
        .add_compiler_pass(
            Pass::new(LoggerChannelPass::new()),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();
    container.compile(false).unwrap();
}

/// `getContainer()`.
#[fixture]
fn container() -> ContainerBuilder {
    let mut container = monolog_container();
    let definition = definition(&container, "monolog.logger_prototype");
    set_handler(&mut container, "monolog.handler.test");
    definition
        .add_method_call(
            "pushHandler",
            php_array![Reference::new("monolog.handler.test")],
            false,
        )
        .unwrap();

    // Handlers
    set_handler(&mut container, "monolog.handler.a");
    set_handler(&mut container, "monolog.handler.b");
    set_handler(&mut container, "monolog.handler.c");

    // Channels
    for name in ["test", "foo", "bar"] {
        let service = Definition::new(
            Some("TestClass"),
            php_array!["false", Reference::new("logger")],
        );
        service.add_tag("monolog.logger", php_array!["channel" => name]);
        container.set_definition(name, service).unwrap();
    }

    container
        .set_parameter(
            "monolog.additional_channels",
            Value::Array(php_array!["additional"]),
        )
        .unwrap();
    container.set_parameter(
        "monolog.handlers_to_channels",
        Value::Array(php_array![
            "monolog.handler.a" => php_array!["type" => "inclusive", "elements" => php_array!["test"]],
            "monolog.handler.b" => Value::Null,
            "monolog.handler.c" => php_array!["type" => "exclusive", "elements" => php_array!["foo"]],
        ]),
    )
        .unwrap();

    compile_with_pass(&mut container);
    container
}

/// `getContainerWithSetter()`.
#[fixture]
fn container_with_setter() -> ContainerBuilder {
    let mut container = monolog_container();
    let definition = definition(&container, "monolog.logger_prototype");
    set_handler(&mut container, "monolog.handler.test");
    definition
        .add_method_call(
            "pushHandler",
            php_array![Reference::new("monolog.handler.test")],
            false,
        )
        .unwrap();

    // Channels
    let service = Definition::new(Some("TestClass"), PhpArray::new());
    service.add_tag("monolog.logger", php_array!["channel" => "test"]);
    service
        .add_method_call("setLogger", php_array![Reference::new("logger")], false)
        .unwrap();
    container.set_definition("foo", service).unwrap();

    container
        .set_parameter(
            "monolog.additional_channels",
            Value::Array(php_array!["additional"]),
        )
        .unwrap();
    container
        .set_parameter(
            "monolog.handlers_to_channels",
            Value::Array(PhpArray::new()),
        )
        .unwrap();

    compile_with_pass(&mut container);
    container
}

/// `getFunctionalContainer()`.
#[fixture]
fn functional_container() -> ContainerBuilder {
    let mut container = ContainerBuilder::new();
    container.set_class_registry(classes());
    container
        .set_parameter("monolog.additional_channels", Value::Array(PhpArray::new()))
        .unwrap();
    container
        .set_parameter(
            "monolog.handlers_to_channels",
            Value::Array(PhpArray::new()),
        )
        .unwrap();
    container
        .set_parameter("monolog.use_microseconds", Value::Bool(true))
        .unwrap();

    let mut container = load_monolog(container);

    container
        .add_compiler_pass(
            Pass::new(LoggerChannelPass::new()),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();

    // disable removing passes to be able to inspect the container before
    // all the inlining optimizations
    container
        .get_compiler_pass_config()
        .set_removing_passes(Vec::new());

    container
}

/// `$calls[$i]` as `[method, arguments]`.
fn call(calls: &PhpArray, i: i64) -> (String, PhpArray) {
    let call = calls.get(&Key::Int(i)).and_then(Value::as_array).unwrap();
    let method = call
        .get(&Key::Int(0))
        .and_then(Value::as_string)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let arguments = call
        .get(&Key::Int(1))
        .and_then(Value::as_array)
        .cloned()
        .unwrap();
    (method, arguments)
}

#[rstest]
fn testProcess(container: ContainerBuilder) {
    assert!(
        container.has_definition("monolog.logger.test"),
        "->process adds a logger service for tagged service"
    );

    let service = definition(&container, "test");
    assert_eq!(
        "monolog.logger.test",
        reference_id(&service.argument(1).unwrap()),
        "->process replaces the logger by the new one"
    );

    // pushHandlers for service "test"
    let expected: [(&str, &[&str]); 3] = [
        (
            "test",
            &[
                "monolog.handler.a",
                "monolog.handler.b",
                "monolog.handler.c",
            ],
        ),
        ("foo", &["monolog.handler.b"]),
        ("bar", &["monolog.handler.b", "monolog.handler.c"]),
    ];

    for (service_name, handlers) in expected {
        let service = definition(&container, service_name);
        let channel = definition(&container, &reference_id(&service.argument(1).unwrap()));

        let calls = channel.method_calls();
        assert_eq!(handlers.len(), calls.len());
        for (i, handler) in (0_i64..).zip(handlers) {
            let (method_name, arguments) = call(&calls, i);
            assert_eq!("pushHandler", method_name);
            assert_eq!(1, arguments.len());
            assert_eq!(*handler, reference_id(arguments.get(&Key::Int(0)).unwrap()));
        }
    }

    assert!(
        container
            .get_definition("monolog.logger.additional")
            .is_ok()
    );
}

#[rstest]
#[case::channel_test("test")]
#[case::channel_foo("foo")]
#[case::channel_bar("bar")]
#[case::channel_additional("additional")]
fn testTypeHintedAliasesExistForEachChannel(
    container: ContainerBuilder,
    #[case] channel_name: &str,
) {
    let alias_name = format!("{LOGGER_INTERFACE} ${channel_name}Logger");
    assert!(
        container.has_alias(&alias_name),
        "type-hinted alias should be exists for each logger channel"
    );
}

#[rstest]
fn testProcessSetters(container_with_setter: ContainerBuilder) {
    let container = container_with_setter;
    assert!(
        container.has_definition("monolog.logger.test"),
        "->process adds a logger service for tagged service"
    );

    let service = definition(&container, "foo");
    let calls = service.method_calls();
    let (_, arguments) = call(&calls, 0);
    assert_eq!(
        "monolog.logger.test",
        reference_id(arguments.get(&Key::Int(0)).unwrap()),
        "->process replaces the logger by the new one in setters"
    );
}

#[rstest]
fn testAutowiredLoggerArgumentsAreReplacedWithChannelLogger(
    functional_container: ContainerBuilder,
) {
    let mut container = functional_container;

    let dummy_service = container
        .register("dummy_service", Some(&class("DummyService")))
        .unwrap();
    dummy_service.set_autowired(true);
    dummy_service.set_public(true);
    dummy_service.add_tag("monolog.logger", php_array!["channel" => "test"]);

    container.compile(false).unwrap();

    assert_eq!(
        "monolog.logger.test",
        reference_id(&dummy_service.argument(0).unwrap())
    );
}

#[rstest]
fn testAutowiredLoggerArgumentsAreReplacedWithChannelLoggerWhenAutoconfigured(
    functional_container: ContainerBuilder,
) {
    let mut container = functional_container;

    container
        .register_for_autoconfiguration(&class("DummyService"))
        .set_property("fake", "dummy");

    let dummy_service = container
        .register("dummy_service", Some(&class("DummyService")))
        .unwrap();
    dummy_service.set_autowired(true);
    dummy_service.set_autoconfigured(true);
    dummy_service.set_public(true);
    dummy_service.add_tag("monolog.logger", php_array!["channel" => "test"]);

    container.compile(false).unwrap();

    assert_eq!(
        "monolog.logger.test",
        reference_id(&definition(&container, "dummy_service").argument(0).unwrap())
    );
}

#[rstest]
fn testAutowiredLoggerArgumentsAreNotReplacedWithChannelLoggerIfLoggerArgumentIsConfiguredExplicitly(
    functional_container: ContainerBuilder,
) {
    let mut container = functional_container;

    let dummy_service = container
        .register("dummy_service", Some(&class("DummyService")))
        .unwrap();
    dummy_service.set_autowired(true);
    dummy_service.add_argument(Reference::new("monolog.logger"));
    dummy_service.add_tag("monolog.logger", php_array!["channel" => "test"]);

    container.compile(false).unwrap();

    assert_eq!(
        "monolog.logger",
        reference_id(&dummy_service.argument(0).unwrap())
    );
}

#[rstest]
fn testChannelBoundToASingleConstructorArgument(functional_container: ContainerBuilder) {
    let mut container = functional_container;

    let dummy_service = container
        .register("dummy_service", Some(&class("DummyServiceWithTwoLoggers")))
        .unwrap();
    dummy_service.set_autowired(true);
    dummy_service.set_autoconfigured(true);
    dummy_service.set_public(true);
    dummy_service.add_tag(
        "monolog.logger",
        php_array!["channel" => "test", "argument" => "logger"],
    );

    container.compile(false).unwrap();

    assert_eq!(
        (
            "monolog.logger.test".to_owned(),
            "monolog.logger".to_owned()
        ),
        (
            reference_id(&dummy_service.argument(0).unwrap()),
            reference_id(&dummy_service.argument(1).unwrap()),
        )
    );
}

#[rstest]
fn testDifferentChannelsBoundToDifferentConstructorArguments(
    functional_container: ContainerBuilder,
) {
    let mut container = functional_container;

    let dummy_service = container
        .register("dummy_service", Some(&class("DummyServiceWithTwoLoggers")))
        .unwrap();
    dummy_service.set_autowired(true);
    dummy_service.set_autoconfigured(true);
    dummy_service.set_public(true);
    dummy_service.add_tag(
        "monolog.logger",
        php_array!["channel" => "test", "argument" => "logger"],
    );
    dummy_service.add_tag(
        "monolog.logger",
        php_array!["channel" => "foo", "argument" => "otherLogger"],
    );

    container.compile(false).unwrap();

    assert_eq!(
        (
            "monolog.logger.test".to_owned(),
            "monolog.logger.foo".to_owned()
        ),
        (
            reference_id(&dummy_service.argument(0).unwrap()),
            reference_id(&dummy_service.argument(1).unwrap()),
        )
    );
}

#[rstest]
fn testChannelBoundToArgumentIsNotConfusedByAFactory(functional_container: ContainerBuilder) {
    let mut container = functional_container;

    let dummy_service = container
        .register("dummy_service", Some(&class("DummyFactoryProduct")))
        .unwrap();
    dummy_service.set_factory(Value::Array(php_array![class("DummyFactory"), "create"]));
    dummy_service.set_autowired(true);
    dummy_service.set_autoconfigured(true);
    dummy_service.set_public(true);
    dummy_service.add_tag(
        "monolog.logger",
        php_array!["channel" => "test", "argument" => "logger"],
    );

    container.compile(false).unwrap();

    // The untagged factory argument keeps the default logger...
    // ...only the factory argument matching the tagged parameter name gets
    // the channel logger, even though the produced class' own (unused)
    // constructor also has a "logger" parameter, at a different position.
    assert_eq!(
        (
            "monolog.logger".to_owned(),
            "monolog.logger.test".to_owned()
        ),
        (
            reference_id(&dummy_service.argument(0).unwrap()),
            reference_id(&dummy_service.argument(1).unwrap()),
        )
    );
}

#[rstest]
fn testTagNotBreakingIfNoLogger(functional_container: ContainerBuilder) {
    let mut container = functional_container;

    let dummy_service = container
        .register("dummy_service", Some("stdClass"))
        .unwrap();
    dummy_service.add_tag("monolog.logger", php_array!["channel" => "test"]);

    container.compile(false).unwrap();

    assert_eq!(0, dummy_service.arguments().len());
}

#[rstest]
fn testChannelsConfigurationOptionSupportsAppChannel(functional_container: ContainerBuilder) {
    let mut container = functional_container;

    container
        .set_parameter(
            "monolog.additional_channels",
            Value::Array(php_array!["app"]),
        )
        .unwrap();

    // the test ensures that the validation does not fail (i.e. it does not
    // throw any exceptions)
    assert!(container.compile(false).is_ok());
}

#[rstest]
#[case::enabled(true)]
#[case::disabled(false)]
fn testEnabledHandler(#[case] enabled: bool) {
    installed();
    let mut container = ContainerBuilder::new();
    container.set_class_registry(CLASSES.clone());
    let loader = MonologExtension::new();

    let config = php_array![
        "handlers" => php_array![
            "main" => php_array![
                "enabled" => enabled,
                "type" => "stream",
                "path" => "%kernel.logs_dir%/%kernel.environment%.log",
                "level" => "debug",
            ],
        ],
    ];

    loader
        .load(&[Value::Array(config)], &mut container)
        .unwrap();

    assert_eq!(enabled, container.has_definition("monolog.handler.main"));
}
