//! Port of Symfony\Bundle\MonologBundle\Tests\DependencyInjection\ConfigurationTest.
//!
//! `processPsr3MessagesProvider`'s "Null" case takes upstream's branch for
//! symfony/config 7.2 and later (the port is 8.1.10).
//!
//! Upstream: symfony/monolog-bundle tests/DependencyInjection/ConfigurationTest.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use php2rs_rustfony_monolog_bundle::dependency_injection::Configuration;
use rstest::{fixture, rstest};
use symfony_config::Processor;
use symfony_config::composer::set_installed_versions;
use symfony_console::output::output::{
    VERBOSITY_DEBUG, VERBOSITY_NORMAL, VERBOSITY_QUIET, VERBOSITY_VERBOSE, VERBOSITY_VERY_VERBOSE,
};

/// `Level::*->value`.
const ALERT: i64 = 550;
const ERROR: i64 = 400;
const WARNING: i64 = 300;
const NOTICE: i64 = 250;
const INFO: i64 = 200;
const DEBUG: i64 = 100;

/// `SyslogUdpHandler::RFC3164` and `RFC5424`.
const RFC3164: i64 = 0;
const RFC5424: i64 = 1;

/// The Composer versions the tree asks for (`interactive_only`), as
/// installed with the bundle.
#[fixture]
fn installed() {
    set_installed_versions([("symfony/monolog-bridge", Some("8.1.6.0"))]);
}

/// `$processor->processConfiguration(new Configuration(), $configs)`.
fn process(configs: Vec<PhpArray>) -> Result<PhpArray, symfony_config::Error> {
    Processor::new().process_configuration(
        &Configuration::new(),
        &PhpArray::list(configs.into_iter().map(Value::Array)),
    )
}

/// `$array[$k1][$k2]...`.
fn at<'a>(array: &'a PhpArray, path: &[&str]) -> &'a Value {
    let (first, rest) = path.split_first().expect("a path");
    let mut value = array.get(&Key::from(*first)).expect(first);
    for key in rest {
        value = value
            .as_array()
            .and_then(|a| a.get(&Key::from(*key)))
            .unwrap_or_else(|| panic!("no key {key} in {path:?}"));
    }
    value
}

fn has(array: &PhpArray, path: &[&str], key: &str) -> bool {
    let value = if path.is_empty() {
        return array.contains_key(&Key::from(key));
    } else {
        at(array, path)
    };
    value
        .as_array()
        .is_some_and(|a| a.contains_key(&Key::from(key)))
}

fn count(value: &Value) -> usize {
    value.as_array().map_or(0, PhpArray::len)
}

fn element(value: &Value, index: i64) -> &Value {
    value
        .as_array()
        .and_then(|a| a.get(&Key::Int(index)))
        .expect("element")
}

#[rstest]
fn testProcessSimpleCase(_installed: ()) {
    let configs = vec![php_array![
        "handlers" => php_array!["foobar" => php_array!["type" => "stream", "path" => "/foo/bar"]],
    ]];

    let config = process(configs).unwrap();

    assert!(has(&config, &[], "handlers"));
    assert!(has(&config, &["handlers"], "foobar"));
    assert_eq!(
        &Value::from("stream"),
        at(&config, &["handlers", "foobar", "type"])
    );
    assert_eq!(
        &Value::from("/foo/bar"),
        at(&config, &["handlers", "foobar", "path"])
    );
    assert_eq!(
        &Value::Bool(false),
        at(&config, &["handlers", "foobar", "nested"])
    );
}

#[rstest]
#[case::inclusive("foo", "foo", true)]
#[case::exclusive("!foo", "foo", false)]
fn testProcessStringChannels(
    _installed: (),
    #[case] string: &str,
    #[case] expected_string: &str,
    #[case] is_inclusive: bool,
) {
    let configs = vec![php_array![
        "handlers" => php_array![
            "foobar" => php_array!["type" => "stream", "path" => "/foo/bar", "channels" => string],
        ],
    ]];

    let config = process(configs).unwrap();
    let channels = at(&config, &["handlers", "foobar", "channels"]);

    assert_eq!(
        (
            &Value::from(if is_inclusive {
                "inclusive"
            } else {
                "exclusive"
            }),
            1,
            &Value::from(expected_string),
        ),
        (
            at(&config, &["handlers", "foobar", "channels", "type"]),
            count(at(&config, &["handlers", "foobar", "channels", "elements"])),
            element(
                at(&config, &["handlers", "foobar", "channels", "elements"]),
                0
            ),
        ),
        "{channels:?}"
    );
}

#[rstest]
fn testUnsetExcludedHttpCodes(_installed: ()) {
    let configs = vec![
        php_array![
            "handlers" => php_array![
                "main" => php_array![
                    "type" => "fingers_crossed",
                    "action_level" => "error",
                    "handler" => "nested",
                    "excluded_http_codes" => php_array![404, 405],
                    "channels" => php_array!["!event"],
                ],
                "nested" => php_array![
                    "type" => "stream",
                    "path" => "%kernel.logs_dir%/%kernel.environment%.log",
                    "level" => "debug",
                ],
            ],
        ],
        php_array![
            "handlers" => php_array![
                "main" => php_array![
                    "type" => "stream",
                    "path" => "%kernel.logs_dir%/%kernel.environment%.log",
                    "level" => "debug",
                    "excluded_http_codes" => false,
                ],
            ],
        ],
    ];

    let config = process(configs).unwrap();

    assert!(!has(&config, &["handlers", "main"], "excluded_http_codes"));
    assert!(
        at(&config, &["handlers", "main", "channels"])
            .as_array()
            .is_some()
    );
}

#[rstest]
#[case::id(Value::from("gelf.publisher"))]
#[case::array(Value::Array(php_array!["id" => "gelf.publisher"]))]
fn testGelfPublisherService(_installed: (), #[case] publisher: Value) {
    let configs = vec![php_array![
        "handlers" => php_array!["gelf" => php_array!["type" => "gelf", "publisher" => publisher]],
    ]];

    let config = process(configs).unwrap();

    assert_eq!(
        (true, false, &Value::from("gelf.publisher")),
        (
            has(&config, &["handlers", "gelf", "publisher"], "id"),
            has(&config, &["handlers", "gelf", "publisher"], "hostname"),
            at(&config, &["handlers", "gelf", "publisher", "id"]),
        )
    );
}

#[rstest]
fn testGelfPublisherWithEncoder(_installed: ()) {
    let configs = vec![php_array![
        "handlers" => php_array![
            "gelf" => php_array![
                "type" => "gelf",
                "publisher" => php_array!["hostname" => "localhost", "encoder" => "compressed_json"],
            ],
        ],
    ]];

    let config = process(configs).unwrap();

    assert_eq!(
        &Value::from("localhost"),
        at(&config, &["handlers", "gelf", "publisher", "hostname"])
    );
    assert_eq!(
        &Value::from("compressed_json"),
        at(&config, &["handlers", "gelf", "publisher", "encoder"])
    );
}

#[rstest]
fn testArrays(_installed: ()) {
    let configs = vec![php_array![
        "handlers" => php_array![
            "foo" => php_array!["type" => "stream", "path" => "/foo", "channels" => php_array!["A", "B"]],
            "bar" => php_array!["type" => "stream", "path" => "/foo", "channels" => php_array!["!C", "!D"]],
        ],
    ]];

    let config = process(configs).unwrap();

    // Check foo
    let foo = at(&config, &["handlers", "foo", "channels", "elements"]);
    assert_eq!(2, count(foo));
    assert_eq!(
        &Value::from("inclusive"),
        at(&config, &["handlers", "foo", "channels", "type"])
    );
    assert_eq!(&Value::from("A"), element(foo, 0));
    assert_eq!(&Value::from("B"), element(foo, 1));

    // Check bar
    let bar = at(&config, &["handlers", "bar", "channels", "elements"]);
    assert_eq!(2, count(bar));
    assert_eq!(
        &Value::from("exclusive"),
        at(&config, &["handlers", "bar", "channels", "type"])
    );
    assert_eq!(&Value::from("C"), element(bar, 0));
    assert_eq!(&Value::from("D"), element(bar, 1));
}

#[rstest]
fn testInvalidArrays(_installed: ()) {
    let configs = vec![php_array![
        "handlers" => php_array![
            "foo" => php_array!["type" => "stream", "path" => "/foo", "channels" => php_array!["A", "!B"]],
        ],
    ]];

    let error = process(configs).unwrap_err();

    assert!(error.class().is_invalid_configuration());
}

#[rstest]
fn testNativeMailerRejectsNewlineInParameters(_installed: ()) {
    let configs = vec![php_array![
        "handlers" => php_array![
            "foo" => php_array![
                "type" => "native_mailer",
                "from_email" => "from@example.com",
                "to_email" => "to@example.com",
                "subject" => "a subject",
                "parameters" => php_array!["-ftest@example.com\nX-Injected: header"],
            ],
        ],
    ]];

    let error = process(configs).unwrap_err();

    assert!(error.class().is_invalid_configuration());
}

#[rstest]
fn testMergingInvalidChannels(_installed: ()) {
    let configs = vec![
        php_array![
            "handlers" => php_array![
                "foo" => php_array!["type" => "stream", "path" => "/foo", "channels" => "A"],
            ],
        ],
        php_array!["handlers" => php_array!["foo" => php_array!["channels" => "!B"]]],
    ];

    let error = process(configs).unwrap_err();

    assert!(error.class().is_invalid_configuration());
}

#[rstest]
fn testWithElasticsearchHandler(_installed: ()) {
    let configs = vec![php_array![
        "handlers" => php_array![
            "elasticsearch" => php_array![
                "type" => "elastic_search",
                "elasticsearch" => php_array!["id" => "elastica.client"],
                "index" => "my-index",
                "document_type" => "my-record",
                "ignore_error" => true,
            ],
        ],
    ]];

    let config = process(configs).unwrap();

    assert_eq!(
        (
            &Value::Bool(true),
            &Value::from("my-record"),
            &Value::from("my-index")
        ),
        (
            at(&config, &["handlers", "elasticsearch", "ignore_error"]),
            at(&config, &["handlers", "elasticsearch", "document_type"]),
            at(&config, &["handlers", "elasticsearch", "index"]),
        )
    );
}

#[rstest]
fn testWithTelegramBotHandler(_installed: ()) {
    let configs = vec![php_array![
        "handlers" => php_array![
            "telegram" => php_array![
                "type" => "telegram",
                "token" => "bot-token",
                "channel" => "-100",
                "topic" => 1234,
            ],
        ],
    ]];

    let config = process(configs).unwrap();

    assert_eq!(
        (
            &Value::from("bot-token"),
            &Value::from("-100"),
            &Value::Int(1234)
        ),
        (
            at(&config, &["handlers", "telegram", "token"]),
            at(&config, &["handlers", "telegram", "channel"]),
            at(&config, &["handlers", "telegram", "topic"]),
        )
    );
}

#[rstest]
#[case::with_strings_only(
    php_array![
        "VERBOSITY_NORMAL" => "NOTICE",
        "verbosity_verbose" => "info",
        "VERBOSITY_very_VERBOSE" => "200",
    ],
    php_array![
        VERBOSITY_NORMAL => NOTICE,
        VERBOSITY_VERBOSE => INFO,
        VERBOSITY_VERY_VERBOSE => 200,
        VERBOSITY_QUIET => ERROR,
        VERBOSITY_DEBUG => DEBUG,
    ],
)]
#[case::with_numeric_index(
    php_array![ALERT, ERROR, WARNING, NOTICE, INFO],
    php_array![
        VERBOSITY_QUIET => ALERT,
        VERBOSITY_NORMAL => ERROR,
        VERBOSITY_VERBOSE => WARNING,
        VERBOSITY_VERY_VERBOSE => NOTICE,
        VERBOSITY_DEBUG => INFO,
    ],
)]
#[case::with_constants(
    php_array![
        VERBOSITY_NORMAL => NOTICE,
        "verbosity_verbose" => "info",
        VERBOSITY_VERY_VERBOSE => INFO,
    ],
    php_array![
        VERBOSITY_NORMAL => NOTICE,
        VERBOSITY_VERBOSE => INFO,
        VERBOSITY_VERY_VERBOSE => INFO,
        VERBOSITY_QUIET => ERROR,
        VERBOSITY_DEBUG => DEBUG,
    ],
)]
fn testWithConsoleHandler(
    _installed: (),
    #[case] verbosity_levels: PhpArray,
    #[case] expected_verbosity_map: PhpArray,
) {
    let configs = vec![php_array![
        "handlers" => php_array![
            "console" => php_array!["type" => "console", "verbosity_levels" => verbosity_levels],
        ],
    ]];

    let config = process(configs).unwrap();

    // assertSame on arrays: the same pairs in the same order.
    assert_eq!(
        (Value::from("console"), true),
        (
            at(&config, &["handlers", "console", "type"]).clone(),
            Value::Array(expected_verbosity_map)
                .identical(at(&config, &["handlers", "console", "verbosity_levels"])),
        )
    );
}

#[rstest]
fn testWithType(_installed: ()) {
    let configs = vec![php_array![
        "handlers" => php_array![
            "foo" => php_array![
                "type" => "stream",
                "path" => "/foo",
                "channels" => php_array!["type" => "inclusive", "elements" => php_array!["A", "B"]],
            ],
        ],
    ]];

    let config = process(configs).unwrap();

    // Check foo
    let foo = at(&config, &["handlers", "foo", "channels", "elements"]);
    assert_eq!(2, count(foo));
    assert_eq!(
        &Value::from("inclusive"),
        at(&config, &["handlers", "foo", "channels", "type"])
    );
    assert_eq!(&Value::from("A"), element(foo, 0));
    assert_eq!(&Value::from("B"), element(foo, 1));
}

#[rstest]
fn testWithFilePermission(_installed: ()) {
    let configs = vec![php_array![
        "handlers" => php_array![
            "foo" => php_array!["type" => "stream", "path" => "/foo", "file_permission" => "0666"],
            "bar" => php_array!["type" => "stream", "path" => "/bar", "file_permission" => 0o777],
        ],
    ]];

    let config = process(configs).unwrap();

    assert!(Value::Int(0o666).identical(at(&config, &["handlers", "foo", "file_permission"])));
    assert!(Value::Int(0o777).identical(at(&config, &["handlers", "bar", "file_permission"])));
}

#[rstest]
fn testWithUseLocking(_installed: ()) {
    let configs = vec![php_array![
        "handlers" => php_array![
            "foo" => php_array!["type" => "stream", "path" => "/foo", "use_locking" => false],
            "bar" => php_array!["type" => "rotating_file", "path" => "/bar", "use_locking" => true],
        ],
    ]];

    let config = process(configs).unwrap();

    assert_eq!(
        &Value::Bool(false),
        at(&config, &["handlers", "foo", "use_locking"])
    );
    assert_eq!(
        &Value::Bool(true),
        at(&config, &["handlers", "bar", "use_locking"])
    );
}

#[rstest]
fn testWithNestedHandler(_installed: ()) {
    let configs = vec![php_array![
        "handlers" => php_array![
            "foobar" => php_array!["type" => "stream", "path" => "/foo/bar", "nested" => true],
        ],
    ]];

    let config = process(configs).unwrap();

    assert_eq!(
        &Value::Bool(true),
        at(&config, &["handlers", "foobar", "nested"])
    );
}

#[rstest]
fn testWithRedisHandler(_installed: ()) {
    let configs = vec![php_array![
        "handlers" => php_array![
            "redis" => php_array![
                "type" => "redis",
                "redis" => php_array![
                    "host" => "127.0.1.1",
                    "password" => "pa$$w0rd",
                    "port" => 1234,
                    "database" => 1,
                    "key_name" => "monolog_redis_test",
                ],
            ],
        ],
    ]];
    let config = process(configs).unwrap();

    let redis = |key| at(&config, &["handlers", "redis", "redis", key]).clone();
    assert_eq!(
        [
            Value::from("127.0.1.1"),
            Value::from("pa$$w0rd"),
            Value::Int(1234),
            Value::Int(1),
            Value::from("monolog_redis_test"),
        ],
        [
            redis("host"),
            redis("password"),
            redis("port"),
            redis("database"),
            redis("key_name"),
        ]
    );

    let configs = vec![php_array![
        "handlers" => php_array![
            "redis" => php_array![
                "type" => "predis",
                "redis" => php_array!["host" => "127.0.1.1", "key_name" => "monolog_redis_test"],
            ],
        ],
    ]];
    let config = process(configs).unwrap();

    let redis = |key| at(&config, &["handlers", "redis", "redis", key]).clone();
    assert_eq!(
        [Value::from("127.0.1.1"), Value::from("monolog_redis_test")],
        [redis("host"), redis("key_name")]
    );
}

#[rstest]
#[case::rfc3164(Some(RFC3164), RFC3164)]
#[case::default_rfc5424(None, RFC5424)]
fn testWithSyslogUdpHandler(_installed: (), #[case] rfc: Option<i64>, #[case] expected_rfc: i64) {
    let mut handler = php_array![
        "type" => "syslogudp",
        "host" => "127.0.0.1",
        "port" => 514,
        "facility" => "USER",
        "level" => "ERROR",
    ];
    if let Some(rfc) = rfc {
        handler.insert("rfc", Value::Int(rfc));
    }
    let configs = vec![php_array!["handlers" => php_array!["syslogudp" => handler]]];

    let config = process(configs).unwrap();

    let syslogudp = |key| at(&config, &["handlers", "syslogudp", key]).clone();
    assert_eq!(
        [
            Value::from("syslogudp"),
            Value::from("127.0.0.1"),
            Value::Int(514),
            Value::from("php"),
            Value::Int(expected_rfc),
        ],
        [
            syslogudp("type"),
            syslogudp("host"),
            syslogudp("port"),
            syslogudp("ident"),
            syslogudp("rfc"),
        ]
    );
}

#[rstest]
#[case::not_specified(php_array![], php_array!["enabled" => Value::Null])]
#[case::null(
    php_array!["process_psr_3_messages" => Value::Null],
    php_array!["enabled" => Value::Null],
)]
#[case::true_(php_array!["process_psr_3_messages" => true], php_array!["enabled" => true])]
#[case::false_(php_array!["process_psr_3_messages" => false], php_array!["enabled" => false])]
#[case::date_format(
    php_array!["process_psr_3_messages" => php_array!["date_format" => "Y"]],
    php_array!["date_format" => "Y", "enabled" => Value::Null],
)]
#[case::enabled_false_and_remove_used(
    php_array![
        "process_psr_3_messages" => php_array!["enabled" => false, "remove_used_context_fields" => true],
    ],
    php_array!["enabled" => false, "remove_used_context_fields" => true],
)]
fn testWithProcessPsr3Messages(
    _installed: (),
    #[case] configuration: PhpArray,
    #[case] processed_configuration: PhpArray,
) {
    // ['type' => 'stream'] + $configuration
    let mut main = php_array!["type" => "stream"];
    for (key, value) in configuration.iter() {
        main.insert(key.clone(), value.clone());
    }
    let configs = vec![php_array!["handlers" => php_array!["main" => main]]];

    let config = process(configs).unwrap();

    // assertEquals on arrays: the same pairs, in any order.
    let actual = at(&config, &["handlers", "main", "process_psr_3_messages"])
        .as_array()
        .expect("an array");
    assert_eq!(
        (processed_configuration.len(), true),
        (
            actual.len(),
            processed_configuration
                .iter()
                .all(|(k, v)| actual.get(k).is_some_and(|a| a.identical(v)))
        )
    );
}
