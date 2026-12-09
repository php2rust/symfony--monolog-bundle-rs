//! Replays `data/extension.json` (`oracle/recorders/extension.php`,
//! `scripts/record.sh extension`): `MonologExtension` on each recorded
//! case, in the container the upstream tests build ("test": with
//! `LoggerChannelPass` and compiled; "load": `load()` only; "yaml": a
//! YAML fixture of the upstream tests), and the definitions, aliases and
//! parameters it leaves, or the exception, compared with PHP's.
//!
//! The class registry is the recorded one: what PHP's reflection says of
//! Monolog's handlers, the bridge's classes and the test fixtures, on an
//! install without the optional packages (gelf, mongodb, elastica,
//! predis, the Redis extension, symfony/http-client-contracts).
//!
//! The "yaml" cases read the fixtures from `upstream/`: they are skipped
//! when it is not fetched.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the container's class registry, the extension and the loader's file locator are shared as Arcs"
)]

use std::path::Path;
use std::sync::{Arc, LazyLock};

use php_value::vectors::decode;
use php_value::{PhpArray, Value};
use serde_json::{Value as Json, json};
use symfony_config::FileLocator;
use symfony_config::composer::set_installed_versions;
use symfony_config::loader::LoaderInterface;
use symfony_dependency_injection::class_metadata::ClassRegistry;
use symfony_dependency_injection::compiler::{Pass, PassType};
use symfony_dependency_injection::extension::ExtensionInterface;
use symfony_dependency_injection::loader::{YamlFileLoader, from_config_error, shared};
use symfony_dependency_injection::recorded_classes::registry;
use symfony_dependency_injection::{ContainerBuilder, Definition, Result};
use symfony_monolog_bundle::dependency_injection::MonologExtension;
use symfony_monolog_bundle::dependency_injection::compiler::LoggerChannelPass;
use symfony_monolog_bundle::register_classes;

use crate::dump::{difference, dump_container};

pub static DATA: LazyLock<Json> = LazyLock::new(|| {
    serde_json::from_str(include_str!("data/extension.json")).expect("extension.json")
});

/// The recorded classes.
pub static CLASSES: LazyLock<Arc<ClassRegistry>> = LazyLock::new(|| {
    let mut classes = registry(&DATA["classes"], "vendor:/");
    register_classes(&mut classes);
    Arc::new(classes)
});

/// The installed versions the tree asks Composer about.
pub fn installed() {
    let versions = DATA["versions"].as_object().expect("versions");
    for (package, version) in versions {
        set_installed_versions([(package.as_str(), version.as_str())]);
    }
}

/// The upstream test directory, when `upstream/` is fetched.
pub fn upstream_tests() -> Option<String> {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../upstream/symfony/monolog-bundle/tests"
    );
    Path::new(dir).is_dir().then(|| dir.to_owned())
}

/// The optimization and removing passes off and `LoggerChannelPass`
/// added, as the tests' `getContainer()` do.
pub fn add_test_passes(container: &mut ContainerBuilder) {
    let config = container.get_compiler_pass_config();
    config.set_optimization_passes(Vec::new());
    config.set_removing_passes(Vec::new());
    container
        .add_compiler_pass(
            Pass::new(LoggerChannelPass::new()),
            PassType::BeforeOptimization,
            0,
        )
        .expect("LoggerChannelPass");
}

/// `FixtureMonologExtensionTestCase::getContainer($fixture)` for the
/// YAML fixtures.
pub fn yaml_container(tests: &str, fixture: &str) -> Result<ContainerBuilder> {
    yaml_container_with(tests, fixture, |_| {})
}

/// [`yaml_container`], with `setup` run on the new container first.
pub fn yaml_container_with(
    tests: &str,
    fixture: &str,
    setup: impl FnOnce(&mut ContainerBuilder),
) -> Result<ContainerBuilder> {
    let mut container = ContainerBuilder::new();
    container.set_class_registry(CLASSES.clone());
    setup(&mut container);
    container.register_extension(Arc::new(MonologExtension::new()));
    let shared = shared(container);
    let loader = YamlFileLoader::new(
        shared.clone(),
        Arc::new(FileLocator::new([format!(
            "{tests}/DependencyInjection/Fixtures/yml"
        )])),
        None,
        false,
    );
    let load_result = loader.load(&Value::from(format!("{fixture}.yml")), None);
    drop(loader);
    let mut container = Arc::try_unwrap(shared)
        .unwrap_or_else(|_| panic!("the only reference"))
        .into_inner()
        .expect("the container lock");
    load_result.map_err(|e| from_config_error(&e))?;
    add_test_passes(&mut container);
    container.compile(false)?;
    Ok(container)
}

/// A "test" or "load" container: the case's parameters and definitions,
/// then `load()`, and for "test" the passes and `compile()`.
fn build(mode: &str, configs: &[PhpArray], case: &Json) -> Result<ContainerBuilder> {
    let mut container = ContainerBuilder::new();
    container.set_class_registry(CLASSES.clone());
    for parameter in case[4].as_array().expect("parameters") {
        container.set_parameter(
            parameter[0].as_str().expect("name"),
            decode(&parameter[1]).expect("value"),
        )?;
    }
    for definition in case[3].as_array().expect("definitions") {
        let Value::Array(arguments) = decode(&definition[2]).expect("arguments") else {
            panic!("arguments");
        };
        let d = Definition::new(definition[1].as_str(), arguments);
        d.set_autoconfigured(definition[3].as_bool().expect("autoconfigured"));
        container.set_definition(definition[0].as_str().expect("id"), d)?;
    }
    if mode == "test" {
        add_test_passes(&mut container);
    }
    MonologExtension::new().load(configs, &mut container)?;
    if mode == "test" {
        container.compile(false)?;
    }
    Ok(container)
}

fn outcome(result: Result<ContainerBuilder>) -> Json {
    match result {
        Ok(container) => dump_container(&container),
        Err(e) => json!(["throws", e.class(), e.message()]),
    }
}

#[test]
fn extension_builds_containers_as_in_php() {
    installed();
    let tests = upstream_tests();
    let mut failures = Vec::new();
    let cases = DATA["cases"].as_array().expect("cases");
    for case in cases {
        let name = case[0].as_str().expect("name");
        let mode = case[1].as_str().expect("mode");
        let actual = if mode == "yaml" {
            let Some(tests) = &tests else {
                eprintln!("skipped {name}: upstream/symfony/monolog-bundle is not fetched");
                continue;
            };
            outcome(yaml_container(tests, case[2].as_str().expect("fixture")))
        } else {
            let Value::Array(configs) = decode(&case[2]).expect("configs") else {
                panic!("{name}: configs");
            };
            let configs: Vec<PhpArray> = configs
                .values()
                .map(|c| c.as_array().cloned().expect("a config array"))
                .collect();
            outcome(build(mode, &configs, case))
        };
        if let Some(d) = difference(name, &case[5], &actual) {
            failures.push(d);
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
