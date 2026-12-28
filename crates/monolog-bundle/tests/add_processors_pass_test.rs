//! Port of Symfony\Bundle\MonologBundle\Tests\DependencyInjection\Compiler\AddProcessorsPassTest.
//!
//! `assertEquals()` of method calls compares the dumped calls
//! (`tests/dump.rs`), which tell a `TypedReference` from a `Reference`.
//!
//! Upstream: symfony/monolog-bundle tests/DependencyInjection/Compiler/AddProcessorsPassTest.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use php2rs_rustfony_monolog_bundle::dependency_injection::compiler::{
    AddProcessorsPass, LoggerChannelPass,
};
use rstest::{fixture, rstest};
use serde_json::Value as Json;
use symfony_dependency_injection::compiler::{Pass, PassType, ResolveChildDefinitionsPass};
use symfony_dependency_injection::{ContainerBuilder, Definition, InvalidBehavior, Reference};

use crate::common::{definition, monolog_container};
use crate::dump::value;

const CONSOLE_HANDLER: &str = "Symfony\\Bridge\\Monolog\\Handler\\ConsoleHandler";

/// `new TypedReference($id, 'TestClass')`.
fn typed(id: &str) -> Value {
    Value::from(Reference::typed(
        id,
        "TestClass",
        InvalidBehavior::default(),
        None,
        PhpArray::new(),
    ))
}

/// `[$method, $arguments]`.
fn method_call(method: &str, arguments: PhpArray) -> Value {
    Value::Array(php_array![method, arguments])
}

/// `['useMicrosecondTimestamps', ['%monolog.use_microseconds%']]`.
fn use_microseconds() -> Value {
    method_call(
        "useMicrosecondTimestamps",
        php_array!["%monolog.use_microseconds%"],
    )
}

/// `assertEquals($expected, $calls)`, on the dumps.
fn assert_calls(expected: &[Value], calls: &PhpArray) {
    let expected = value(&Value::Array(PhpArray::list(expected.iter().cloned())));
    let actual: Json = value(&Value::Array(calls.clone()));
    assert_eq!(expected, actual);
}

fn add_processor(container: &mut ContainerBuilder, id: &str, tags: &[PhpArray]) {
    let service = Definition::new(Some("TestClass"), PhpArray::new());
    for tag in tags {
        service.add_tag("monolog.processor", tag.clone());
    }
    container.set_definition(id, service).unwrap();
}

/// `getContainer()`.
#[fixture]
fn container() -> ContainerBuilder {
    let mut container = monolog_container();

    container
        .set_parameter(
            "monolog.additional_channels",
            Value::Array(php_array!["test"]),
        )
        .unwrap();
    container
        .set_parameter(
            "monolog.handlers_to_channels",
            Value::Array(PhpArray::new()),
        )
        .unwrap();

    let definition = definition(&container, "monolog.logger_prototype");
    container
        .set_parameter(
            "monolog.handler.console.class",
            Value::from(CONSOLE_HANDLER),
        )
        .unwrap();
    for id in [
        "monolog.handler.test",
        "handler_test",
        "monolog.handler.priority_test",
        "monolog.handler.priority_test_2",
    ] {
        container
            .set_definition(
                id,
                Definition::new(
                    Some("%monolog.handler.console.class%"),
                    php_array![100, false],
                ),
            )
            .unwrap();
    }
    container
        .set_alias("monolog.handler.test2", "handler_test")
        .unwrap();
    for handler in [
        "monolog.handler.test",
        "monolog.handler.test2",
        "monolog.handler.priority_test",
        "monolog.handler.priority_test_2",
    ] {
        definition
            .add_method_call("pushHandler", php_array![Reference::new(handler)], false)
            .unwrap();
    }

    add_processor(&mut container, "test", &[php_array!["handler" => "test"]]);
    add_processor(&mut container, "test2", &[php_array!["handler" => "test2"]]);
    add_processor(
        &mut container,
        "processor+10",
        &[php_array!["handler" => "priority_test", "priority" => 10]],
    );
    add_processor(
        &mut container,
        "processor-10",
        &[php_array!["handler" => "priority_test", "priority" => -10]],
    );
    add_processor(
        &mut container,
        "processor+20",
        &[php_array!["handler" => "priority_test", "priority" => 20]],
    );
    add_processor(
        &mut container,
        "processor+35+25",
        &[
            php_array!["handler" => "priority_test", "priority" => 35],
            php_array!["handler" => "priority_test_2", "priority" => 25],
        ],
    );
    add_processor(
        &mut container,
        "processor+25+35",
        &[
            php_array!["handler" => "priority_test", "priority" => 25],
            php_array!["handler" => "priority_test_2", "priority" => 35],
        ],
    );
    add_processor(
        &mut container,
        "processor_all_channels+0",
        &[php_array!["priority" => 0]],
    );
    add_processor(
        &mut container,
        "processor_test_channel-25",
        &[php_array!["channel" => "test", "priority" => -25]],
    );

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
    container
        .add_compiler_pass(
            Pass::new(AddProcessorsPass::new()),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();
    container.compile(false).unwrap();

    container
}

fn push_processor(processor: Value) -> Value {
    method_call("pushProcessor", php_array![processor])
}

#[rstest]
fn testHandlerProcessors(container: ContainerBuilder) {
    let calls = |id| definition(&container, id).method_calls();

    assert_calls(
        &[push_processor(typed("test"))],
        &calls("monolog.handler.test"),
    );
    assert_calls(&[push_processor(typed("test2"))], &calls("handler_test"));
    assert_calls(
        &[
            push_processor(typed("processor-10")),
            push_processor(typed("processor+10")),
            push_processor(typed("processor+20")),
            push_processor(typed("processor+25+35")),
            push_processor(typed("processor+35+25")),
        ],
        &calls("monolog.handler.priority_test"),
    );
    assert_calls(
        &[
            push_processor(typed("processor+35+25")),
            push_processor(typed("processor+25+35")),
        ],
        &calls("monolog.handler.priority_test_2"),
    );
    assert_calls(
        &[
            use_microseconds(),
            push_processor(typed("processor_all_channels+0")),
        ],
        &calls("monolog.logger"),
    );
    assert_calls(
        &[
            push_processor(typed("processor_test_channel-25")),
            push_processor(typed("processor_all_channels+0")),
        ],
        &calls("monolog.logger.test"),
    );
}

#[test]
fn testFailureOnHandlerWithoutPushProcessor() {
    let mut container = monolog_container();

    let service = Definition::new(Some("Monolog\\Handler\\NullHandler"), PhpArray::new());
    service.add_tag("monolog.processor", php_array!["handler" => "test3"]);
    container
        .set_definition("monolog.handler.test3", service)
        .unwrap();

    let config = container.get_compiler_pass_config();
    config.set_optimization_passes(Vec::new());
    config.set_removing_passes(Vec::new());
    container
        .add_compiler_pass(
            Pass::new(AddProcessorsPass::new()),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();

    let error = container.compile(false).unwrap_err();
    assert_eq!(
        ("InvalidArgumentException".to_owned(), true),
        (
            error.class(),
            error
                .message()
                .contains("The \"test3\" handler does not accept processors")
        )
    );
}

fn reference(id: &str) -> Value {
    Value::from(Reference::new(id))
}

#[rstest]
#[case::with_empty_tag(
    vec![PhpArray::new()],
    vec![use_microseconds(), push_processor(reference("TestClass"))],
    vec![push_processor(reference("TestClass"))],
)]
#[case::with_app_channel(
    vec![PhpArray::new(), php_array!["channel" => "app"]],
    vec![use_microseconds(), push_processor(reference("TestClass"))],
    vec![],
)]
#[case::with_my_channel_channel(
    vec![PhpArray::new(), php_array!["channel" => "my_channel"]],
    vec![use_microseconds()],
    vec![push_processor(reference("TestClass"))],
)]
#[case::with_method_and_no_channel(
    vec![PhpArray::new(), php_array!["method" => "foo"]],
    vec![
        use_microseconds(),
        push_processor(Value::Array(php_array![reference("TestClass"), "foo"])),
    ],
    vec![push_processor(Value::Array(php_array![reference("TestClass"), "foo"]))],
)]
fn testEmptyTagsAreIgnoredWhenNonEmptyArePresent(
    #[case] tag_attributes_list: Vec<PhpArray>,
    #[case] expected_logger_calls: Vec<Value>,
    #[case] expected_my_channel_logger_calls: Vec<Value>,
) {
    let mut container = monolog_container();

    container
        .set_parameter(
            "monolog.additional_channels",
            Value::Array(php_array!["my_channel"]),
        )
        .unwrap();
    container
        .set_parameter(
            "monolog.handlers_to_channels",
            Value::Array(PhpArray::new()),
        )
        .unwrap();

    let mut tags = PhpArray::new();
    tags.insert(
        Key::from("monolog.processor"),
        Value::Array(PhpArray::list(
            tag_attributes_list.into_iter().map(Value::Array),
        )),
    );
    container
        .register("TestClass", None)
        .unwrap()
        .set_tags(tags);

    let config = container.get_compiler_pass_config();
    config.set_optimization_passes(Vec::new());
    config.set_removing_passes(Vec::new());
    container
        .add_compiler_pass(
            Pass::new(ResolveChildDefinitionsPass::new()),
            PassType::Optimize,
            0,
        )
        .unwrap();
    container
        .add_compiler_pass(
            Pass::new(LoggerChannelPass::new()),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();
    container
        .add_compiler_pass(
            Pass::new(AddProcessorsPass::new()),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();
    container.compile(false).unwrap();

    assert_calls(
        &expected_logger_calls,
        &definition(&container, "monolog.logger").method_calls(),
    );
    assert_calls(
        &expected_my_channel_logger_calls,
        &definition(&container, "monolog.logger.my_channel").method_calls(),
    );
}
