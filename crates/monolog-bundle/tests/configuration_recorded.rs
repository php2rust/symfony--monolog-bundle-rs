//! The `monolog` tree against PHP: the processed configuration (or the
//! exception) and the deprecations for each recorded case, and the
//! YAML and XML reference dumps (`scripts/record.sh configuration`,
//! `tests/data/configuration.json`).
//!
//! PHP's own deprecations (`octdec()`'s invalid characters) are not
//! reported by the port: only symfony/deprecation-contracts' ("Since
//! ...") are compared. A `TypeError` that PHP raises in user code names
//! the calling file (", called in ..."): the message is compared up to
//! that point.
//!
//! Upstream: none

use std::sync::LazyLock;

use php2rs_compatibility_tools::value::Value;
use php2rs_compatibility_tools::value::vectors::{Outcome, base64, decode, outcome};
use php2rs_rustfony_monolog_bundle::dependency_injection::Configuration;
use serde_json::Value as Json;
use symfony_config::Processor;
use symfony_config::composer::set_installed_versions;
use symfony_config::definition::dumper::{XmlReferenceDumper, YamlReferenceDumper};

static DATA: LazyLock<Json> = LazyLock::new(|| {
    serde_json::from_str(include_str!("data/configuration.json")).expect("configuration.json")
});

fn installed() {
    let versions = DATA["versions"].as_object().expect("versions");
    for (package, version) in versions {
        set_installed_versions([(package.as_str(), version.as_str())]);
    }
}

fn recorded_text(key: &str) -> String {
    String::from_utf8(base64(DATA[key].as_str().expect(key)).expect("base64")).expect("utf-8")
}

/// A `TypeError` message without its ", called in ..." suffix.
fn without_caller(message: &str) -> &str {
    message.split(", called in ").next().unwrap_or(message)
}

#[test]
fn processed_configurations() {
    installed();
    let mut failures = Vec::new();
    let cases = DATA["cases"].as_array().expect("cases");
    for case in cases {
        let name = case[0].as_str().expect("name");
        let Value::Array(configs) = decode(&case[1]).expect("configs") else {
            panic!("{name}: configs");
        };
        let expected = outcome(&case[2]).expect("outcome");
        let expected_deprecations: Vec<String> = case[3]
            .as_array()
            .expect("deprecations")
            .iter()
            .filter_map(|d| d.as_str())
            .filter(|d| d.starts_with("Since "))
            .map(str::to_owned)
            .collect();

        let (result, deprecations) = symfony_deprecation_contracts::collect(|| {
            Processor::new().process_configuration(&Configuration::new(), &configs)
        });
        let deprecations: Vec<String> = deprecations
            .iter()
            .map(|d| String::from_utf8_lossy(&d.message).into_owned())
            .collect();
        let actual = match result {
            Ok(config) => Outcome::Value(Value::Array(config)),
            Err(e) => Outcome::Throws {
                class: e.class().name().to_owned(),
                message: String::from_utf8_lossy(e.get_message()).into_owned(),
            },
        };
        let same = match (&expected, &actual) {
            (Outcome::Value(e), Outcome::Value(a)) => e.identical(a),
            (
                Outcome::Throws { class, message },
                Outcome::Throws {
                    class: actual_class,
                    message: actual_message,
                },
            ) => class == actual_class && without_caller(message) == actual_message,
            _ => false,
        };
        if !same {
            failures.push(format!("{name}:\n  php:  {expected:?}\n  rust: {actual:?}"));
        } else if deprecations != expected_deprecations {
            failures.push(format!(
                "{name}: deprecations\n  php:  {expected_deprecations:?}\n  rust: {deprecations:?}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

#[test]
fn yaml_reference_dump() {
    installed();
    let dump = YamlReferenceDumper::new()
        .dump(&Configuration::new())
        .expect("dump");

    assert_eq!(recorded_text("yaml"), String::from_utf8_lossy(&dump));
}

#[test]
fn xml_reference_dump() {
    installed();
    let dump = XmlReferenceDumper::new()
        .dump(&Configuration::new(), None)
        .expect("dump");

    assert_eq!(recorded_text("xml"), String::from_utf8_lossy(&dump));
}
