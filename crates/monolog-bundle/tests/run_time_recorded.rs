//! Replays `data/run_time.json` (`oracle/recorders/run_time.php`,
//! `scripts/record.sh run_time`): a compiled container logs the recorded
//! records, and its handlers write the files that they write in PHP.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the container and its class registry are shared (Arc)"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::{env, fs, process};

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_rustfony_monolog_bundle::services::logger_of;
use php2rs_rustfony_monolog_bundle::{MonologBundle, register_classes};
use rstest::rstest;
use serde_json::Value as Json;
use symfony_dependency_injection::alias::Alias;
use symfony_dependency_injection::class_metadata::ClassRegistry;
use symfony_dependency_injection::kernel::BundleInterface;
use symfony_dependency_injection::loader::{SharedContainer, lock, shared};
use symfony_dependency_injection::service_object::call_method;
use symfony_dependency_injection::{ContainerBuilder, Definition, InvalidBehavior};

use crate::extension_recorded::{CLASSES, installed};

static DATA: LazyLock<Json> = LazyLock::new(|| {
    serde_json::from_str(include_str!("data/run_time.json")).expect("run_time.json")
});

/// A new directory for the files of a case.
pub fn directory(case: &str) -> PathBuf {
    let directory = env::temp_dir().join(format!("monolog-{}-{case}", process::id()));
    fs::create_dir_all(&directory).expect("the directory");
    directory
}

/// A recorded value, with `directory` in the place of "DIR".
pub fn value(json: &Json, directory: &str) -> Value {
    match json {
        Json::Null => Value::Null,
        Json::Bool(value) => Value::from(*value),
        Json::Number(number) => number.as_i64().map_or_else(
            || Value::from(number.as_f64().unwrap_or_default()),
            Value::from,
        ),
        Json::String(text) => Value::from(text.replace("DIR", directory)),
        Json::Array(values) => Value::Array(PhpArray::list(
            values.iter().map(|json| value(json, directory)),
        )),
        Json::Object(values) => Value::Array(array(values, directory)),
    }
}

fn array(values: &serde_json::Map<String, Json>, directory: &str) -> PhpArray {
    let mut array = PhpArray::new();
    for (key, json) in values {
        array.insert(key.as_str(), value(json, directory));
    }
    array
}

/// The compiled container of a case.
fn container(case: &Json, directory: &str) -> SharedContainer {
    container_with(case, directory, CLASSES.clone(), |_| {})
}

/// The compiled container of a case with `classes`, and with what
/// `prepare` adds before the container is compiled.
pub fn container_with(
    case: &Json,
    directory: &str,
    classes: Arc<ClassRegistry>,
    prepare: impl FnOnce(&mut ContainerBuilder),
) -> SharedContainer {
    installed();
    let mut container = ContainerBuilder::new();
    container.set_class_registry(classes);
    for (name, parameter) in [
        ("kernel.debug", Value::from(false)),
        ("kernel.environment", Value::from("prod")),
        ("kernel.project_dir", Value::from(directory)),
        ("kernel.cache_dir", Value::from(directory)),
        ("kernel.logs_dir", Value::from(directory)),
    ] {
        container.set_parameter(name, parameter).expect(name);
    }
    let bundle = MonologBundle::new();
    let extension = bundle.get_container_extension().expect("the extension");
    container.register_extension(extension.expect("an extension"));
    let Value::Array(config) = value(&case["config"], directory) else {
        panic!("the configuration is not an array");
    };
    container
        .load_from_extension("monolog", Some(config))
        .expect("loadFromExtension()");
    for (id, service) in case["services"].as_object().into_iter().flatten() {
        let arguments = match value(&service["arguments"], directory) {
            Value::Array(arguments) => arguments,
            _ => PhpArray::new(),
        };
        let definition = Definition::new(service["class"].as_str(), arguments);
        for (tag, attributes) in service["tags"].as_object().into_iter().flatten() {
            let attributes = attributes.as_object();
            definition.add_tag(
                tag,
                attributes.map_or_else(PhpArray::new, |values| array(values, directory)),
            );
        }
        container.set_definition(id, definition).expect(id);
    }
    bundle.build(&mut container).expect("build()");
    for channel in ["app", "security", "mail"] {
        let id = match channel {
            "app" => "monolog.logger".to_owned(),
            channel => format!("monolog.logger.{channel}"),
        };
        if channel == "app" || case["config"]["channels"].is_array() {
            container
                .set_alias(&format!("test.{channel}"), Alias::new(&id, true))
                .expect("an alias");
        }
    }
    prepare(&mut container);
    container.compile(false).expect("compile()");
    let container = shared(container);
    lock(&container).set_shared(Arc::downgrade(&container));
    container
}

/// A text without what differs at each run: the directory and the time.
fn clean(text: &str, directory: &str) -> String {
    let text = text.replace(directory, "DIR");
    text.lines()
        .map(|line| match line.split_once(':') {
            Some((time, rest)) if time.len() == 10 && time.parse::<u64>().is_ok() => {
                format!("TIME:{rest}\n")
            }
            _ => format!("{}\n", without_dates(line)),
        })
        .collect()
}

/// `text` with "TIME" in the place of each date with a time, and "DATE"
/// in the place of each other date.
fn without_dates(text: &str) -> String {
    const LENGTH: usize = "0000-00-00".len();
    let is_date = |text: &str| {
        text.bytes().enumerate().all(|(at, byte)| match at {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
    };
    let mut cleaned = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        if rest.get(..LENGTH).is_some_and(is_date) {
            rest = &rest[LENGTH..];
            if rest.starts_with('T') {
                cleaned.push_str("TIME");
                rest = rest.trim_start_matches(|c: char| {
                    c.is_ascii_digit() || matches!(c, 'T' | '.' | '+' | ':' | '-')
                });
            } else {
                cleaned.push_str("DATE");
            }
        } else {
            cleaned.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    cleaned
}

fn files(directory: &Path) -> BTreeMap<String, String> {
    let root = directory.to_string_lossy();
    fs::read_dir(directory)
        .expect("the directory")
        .map(|entry| {
            let entry = entry.expect("a file");
            let name = clean(&entry.file_name().to_string_lossy(), &root);
            let text = fs::read_to_string(entry.path()).expect("the text");
            (name.trim_end().to_owned(), clean(&text, &root))
        })
        .collect()
}

#[rstest]
#[case::stream("stream")]
#[case::level("level")]
#[case::no_interpolation("no_interpolation")]
#[case::used_context_removed("used_context_removed")]
#[case::fingers_crossed("fingers_crossed")]
#[case::fingers_crossed_not_activated("fingers_crossed_not_activated")]
#[case::fingers_crossed_small_buffer("fingers_crossed_small_buffer")]
#[case::filter("filter")]
#[case::filter_list("filter_list")]
#[case::buffer("buffer")]
#[case::buffer_flushed("buffer_flushed")]
#[case::deduplication("deduplication")]
#[case::group("group")]
#[case::whatfailuregroup("whatfailuregroup")]
#[case::fallbackgroup("fallbackgroup")]
#[case::rotating_file("rotating_file")]
#[case::bubble("bubble")]
#[case::null("null")]
#[case::channels("channels")]
#[case::json("json")]
#[case::logstash("logstash")]
#[case::stacktraces("stacktraces")]
#[case::no_stacktraces("no_stacktraces")]
#[case::processors("processors")]
fn the_handlers_write_what_they_write_in_php(#[case] name: &str) {
    let case = &DATA[name];
    let directory = directory(name);
    let root = directory.to_string_lossy();
    let container = container(case, &root);
    let get = |id: &str| {
        lock(&container)
            .get(id, InvalidBehavior::Exception)
            .expect(id)
            .expect("a service")
    };

    for record in case["records"].as_array().expect("records") {
        let logger = get(&format!("test.{}", record[0].as_str().expect("a channel")));
        let arguments = [
            value(&record[1], &root),
            value(&record[2], &root),
            value(&record[3], &root),
        ];
        call_method(&logger, "log", &arguments).expect("log()");
    }
    call_method(&get("monolog.handler_lifecycle_manager"), "close", &[]).expect("close()");
    let files = files(&directory);
    fs::remove_dir_all(&directory).expect("the directory is removed");

    let expected: BTreeMap<String, String> =
        serde_json::from_value(case["files"].clone()).expect("files");
    assert_eq!(expected, files);
}

#[test]
fn a_service_gives_its_logger() {
    let container = container(&DATA["stream"], &env::temp_dir().to_string_lossy());

    let logger = lock(&container)
        .get("test.app", InvalidBehavior::Exception)
        .expect("the service");

    let logger: Option<Arc<monolog::Logger>> = logger.as_ref().and_then(logger_of);
    assert_eq!(Some("app"), logger.as_ref().map(|logger| logger.get_name()));
}

/// What PHP's reflection says of Monolog's classes is the same in a
/// registry that did not know them.
#[rstest]
#[case::logger("Monolog\\Logger")]
#[case::stream("Monolog\\Handler\\StreamHandler")]
#[case::fingers_crossed("Monolog\\Handler\\FingersCrossedHandler")]
#[case::filter("Monolog\\Handler\\FilterHandler")]
#[case::group("Monolog\\Handler\\GroupHandler")]
#[case::null("Monolog\\Handler\\NullHandler")]
#[case::noop("Monolog\\Handler\\NoopHandler")]
#[case::uid("Monolog\\Processor\\UidProcessor")]
fn an_empty_registry_learns_the_classes(#[case] class: &str) {
    let mut registry = ClassRegistry::new();
    register_classes(&mut registry);
    let facts = |registry: &ClassRegistry| {
        let metadata = registry.class(class)?;
        Some((
            registry.find_method(&metadata, "pushProcessor").is_some(),
            registry.is_a(class, "Monolog\\Handler\\HandlerInterface"),
            registry.is_a(class, "Monolog\\ResettableInterface"),
            registry.is_a(class, "Psr\\Log\\LoggerInterface"),
        ))
    };

    let learned = facts(&registry);

    assert!(learned.is_some());
    assert_eq!(facts(&CLASSES), learned);
}
