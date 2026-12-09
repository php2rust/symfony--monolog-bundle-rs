//! Port of Symfony\Bundle\MonologBundle\DependencyInjection\MonologExtension:
//! the `monolog` extension, which loads `config/monolog.php` and registers
//! one service for each configured handler.
//!
//! What upstream asks PHP: `class_exists()`, `interface_exists()`,
//! `method_exists()` and `is_subclass_of()` look the class up in the
//! container's class registry; `sha1()`, `base64_encode()` and
//! `json_encode()` come from the sha1 and base64 crates and php-value.
//! The service file is the ported one ([`crate::config`]).
//!
//! Symfony source copyright (c) Fabien Potencier; distributed under MIT.
//!
//! Upstream: symfony/monolog-bundle src/DependencyInjection/MonologExtension.php

#![expect(
    clippy::disallowed_types,
    reason = "attribute configurators are shared callables (Arc), as the container stores them"
)]

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{mem, str};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use php_value::json::encode;
use php_value::{Key, PhpArray, PhpString, Value};
use sha1::{Digest, Sha1};
use symfony_config::FileLocator;
use symfony_config::definition::ConfigurationInterface;
use symfony_config::loader::LoaderInterface;
use symfony_dependency_injection::argument::BoundArgument;
use symfony_dependency_injection::class_metadata::{
    AttributeMetadata, ClassKind, ClassRegistry, Reflector,
};
use symfony_dependency_injection::container_builder::{
    AttributeConfigurator, AttributeConfiguratorReflector,
};
use symfony_dependency_injection::extension::extension_trait::with_shared;
use symfony_dependency_injection::extension::{Extension, ExtensionInterface};
use symfony_dependency_injection::loader::{
    PhpFileLoader, SharedContainer, from_config_error, lock,
};
use symfony_dependency_injection::{
    ContainerBuilder, Definition, Error, ErrorKind, Reference, Result,
};

use super::configuration::{self, Configuration};
use crate::config::{CONFIG_DIR, php_files};
use crate::php::{empty, get, is, isset};

/// `MonologExtension::class`.
pub const CLASS: &str = "Symfony\\Bundle\\MonologBundle\\DependencyInjection\\MonologExtension";

/// `FormatterConfigurator::class`.
pub const FORMATTER_CONFIGURATOR: &str =
    "Symfony\\Bundle\\MonologBundle\\DependencyInjection\\FormatterConfigurator";

const AS_MONOLOG_PROCESSOR: &str = "Monolog\\Attribute\\AsMonologProcessor";
const WITH_MONOLOG_CHANNEL: &str = "Monolog\\Attribute\\WithMonologChannel";
const ERROR_LEVEL_ACTIVATION_STRATEGY: &str =
    "Monolog\\Handler\\FingersCrossed\\ErrorLevelActivationStrategy";
const HANDLER_INTERFACE: &str = "Monolog\\Handler\\HandlerInterface";
const PROCESSOR_INTERFACE: &str = "Monolog\\Processor\\ProcessorInterface";
const PSR_LOG_MESSAGE_PROCESSOR: &str = "Monolog\\Processor\\PsrLogMessageProcessor";
const RESETTABLE_INTERFACE: &str = "Monolog\\ResettableInterface";
const HTTP_CODE_ACTIVATION_STRATEGY: &str =
    "Symfony\\Bridge\\Monolog\\Handler\\FingersCrossed\\HttpCodeActivationStrategy";
const TOKEN_PROCESSOR: &str = "Symfony\\Bridge\\Monolog\\Processor\\TokenProcessor";
const HTTP_CLIENT_INTERFACE: &str = "Symfony\\Contracts\\HttpClient\\HttpClientInterface";

/// What `buildHandler()` remembers between handlers.
#[derive(Debug, Default)]
struct State {
    /// `$nestedHandlers`.
    nested_handlers: Vec<String>,
    /// `$disabledHandlers`, by name.
    disabled_handlers: Vec<String>,
}

impl State {
    /// `markNestedHandler($nestedHandlerId)`.
    fn mark_nested_handler(&mut self, nested_handler_id: &str) {
        if self.nested_handlers.iter().any(|h| h == nested_handler_id) {
            return;
        }

        self.nested_handlers.push(nested_handler_id.to_owned());
    }
}

/// `final class MonologExtension extends Extension`.
#[derive(Debug)]
pub struct MonologExtension {
    base: Extension,
    state: Mutex<State>,
}

impl Default for MonologExtension {
    fn default() -> Self {
        Self::new()
    }
}

impl MonologExtension {
    /// `new MonologExtension()`.
    pub fn new() -> Self {
        Self {
            base: Extension::new(CLASS),
            state: Mutex::default(),
        }
    }

    /// The `Extension` base.
    pub const fn base(&self) -> &Extension {
        &self.base
    }

    /// `getNamespace()`.
    pub const fn get_namespace() -> &'static str {
        "http://symfony.com/schema/dic/monolog"
    }

    fn state(&self) -> Result<MutexGuard<'_, State>> {
        self.state
            .lock()
            .map_err(|_| Error::runtime("The MonologExtension state lock is poisoned."))
    }

    /// `load()` on the shared container.
    fn load_shared(&self, configs: &[PhpArray], shared: &SharedContainer) -> Result<()> {
        let configuration = self
            .base
            .get_configuration(&mut lock(shared), || Box::new(Configuration::new()))?
            .ok_or_else(|| Error::runtime("The monolog configuration is missing."))?;
        let config = self.base.process_configuration(&*configuration, configs)?;
        let config = Value::Array(config);

        let mut state = mem::take(&mut *self.state()?);
        let result = load_config(&config, shared, &mut state);
        *self.state()? = state;
        result?;

        let mut c = lock(shared);
        c.set_parameter(
            "monolog.additional_channels",
            get(&config, "channels")
                .filter(|v| !v.is_null())
                .cloned()
                .unwrap_or_else(|| Value::Array(PhpArray::new())),
        )?;

        c.register_for_autoconfiguration(PROCESSOR_INTERFACE)
            .add_tag("monolog.processor", PhpArray::new());
        c.register_for_autoconfiguration(RESETTABLE_INTERFACE)
            .add_tag("kernel.reset", tag_attributes(&[("method", "reset")]));
        c.register_for_autoconfiguration(TOKEN_PROCESSOR)
            .add_tag("monolog.processor", PhpArray::new());

        let classes = c.class_registry();
        if interface_exists(&classes, HTTP_CLIENT_INTERFACE) {
            let handler_autoconfiguration = c.register_for_autoconfiguration(HANDLER_INTERFACE);
            let mut bindings = handler_autoconfiguration.bindings();
            let key = Key::from(HTTP_CLIENT_INTERFACE);
            if bindings.get(&key).is_none() {
                bindings.insert(
                    key,
                    BoundArgument::new(
                        Value::from(Reference::new("monolog.http_client")),
                        false,
                        0,
                        None,
                    )
                    .to_value(),
                );
            }
            handler_autoconfiguration.set_bindings(&bindings);
        }

        let (configurator, reflector) = as_monolog_processor_configurator();
        c.register_attribute_for_autoconfiguration_with_reflector(
            AS_MONOLOG_PROCESSOR,
            configurator,
            reflector,
        );
        c.register_attribute_for_autoconfiguration(
            WITH_MONOLOG_CHANNEL,
            Arc::new(|definition, attribute, _reflector| {
                definition.add_tag("monolog.logger", channel_tag(attribute, None));
                Ok(())
            }),
        );
        c.register_attribute_for_autoconfiguration_with_reflector(
            WITH_MONOLOG_CHANNEL,
            Arc::new(|definition, attribute, reflector| {
                let argument = match reflector {
                    Reflector::Parameter { parameter, .. } => Some(parameter.name.as_str()),
                    _ => None,
                };
                definition.add_tag("monolog.logger", channel_tag(attribute, argument));
                Ok(())
            }),
            AttributeConfiguratorReflector::Typed(vec!["ReflectionParameter".to_owned()]),
        );

        drop(c);
        Ok(())
    }
}

/// The `if (isset($config['handlers']))` part of `load()`.
fn load_config(config: &Value, shared: &SharedContainer, state: &mut State) -> Result<()> {
    if !isset(config, "handlers") {
        return Ok(());
    }

    load_service_file(shared, "monolog.php")?;

    let mut c = lock(shared);
    c.set_parameter(
        "monolog.use_microseconds",
        value(config, "use_microseconds"),
    )?;

    let timezone = value(config, "timezone");
    if !timezone.is_null() {
        let prototype = c.get_definition("monolog.logger_prototype")?;
        prototype.set_argument(1, Value::Array(PhpArray::new()));
        prototype.set_argument(2, Value::Array(PhpArray::new()));
        prototype.set_argument(
            3,
            Definition::new(Some("DateTimeZone"), PhpArray::list([timezone])),
        );
    }

    let configured = value(config, "handlers");
    let configured = configured.as_array().cloned().unwrap_or_default();

    // Collect disabled handlers first so that group members referencing
    // them can be skipped, regardless of the order they are declared in.
    for (name, handler) in configured.iter() {
        if !get(handler, "enabled").is_some_and(Value::is_truthy) {
            state.disabled_handlers.push(key_string(name));
        }
    }

    let mut handlers: BTreeMap<i64, Vec<(String, Value)>> = BTreeMap::new();
    for (name, handler) in configured.iter() {
        if !get(handler, "enabled").is_some_and(Value::is_truthy) {
            continue;
        }
        let priority = get(handler, "priority").map_or(0, int);
        let id = build_handler(&mut c, state, &key_string(name), handler)?;
        let channels = if empty(handler, "channels") {
            Value::Null
        } else {
            value(handler, "channels")
        };
        handlers.entry(priority).or_default().push((id, channels));
    }

    let mut handlers_to_channels = PhpArray::new();
    for priority_handlers in handlers.values() {
        for (id, channels) in priority_handlers.iter().rev() {
            if !state.nested_handlers.contains(id) {
                handlers_to_channels.insert(id.as_str(), channels.clone());
            }
        }
    }
    c.set_parameter(
        "monolog.handlers_to_channels",
        Value::Array(handlers_to_channels),
    )?;

    drop(c);
    Ok(())
}

/// `$loader->load($file)` with a `PhpFileLoader` on `config/`.
fn load_service_file(shared: &SharedContainer, file: &str) -> Result<()> {
    let dir = format!("vendor://{CONFIG_DIR}");
    let loader = PhpFileLoader::new(
        shared.clone(),
        Arc::new(FileLocator::new([dir.as_bytes()])),
        None,
        false,
    );
    for (path, php) in php_files() {
        loader.register(&path, php);
    }
    loader
        .load(&Value::from(file), None)
        .map(|_| ())
        .map_err(|e| from_config_error(&e))
}

/// `buildHandler($container, $name, $handler)`.
#[expect(
    clippy::too_many_lines,
    reason = "one upstream method, kept in its order"
)]
fn build_handler(
    container: &mut ContainerBuilder,
    state: &mut State,
    name: &str,
    handler: &Value,
) -> Result<String> {
    let handler_id = get_handler_id(name);
    if is(handler, "type", "service") {
        container.set_alias(&handler_id, string(&value(handler, "id")).as_str())?;

        if !empty(handler, "nested") && matches!(get(handler, "nested"), Some(Value::Bool(true))) {
            state.mark_nested_handler(&handler_id);
        }

        return Ok(handler_id);
    }

    let classes = container.class_registry();
    let handler_type = string(&value(handler, "type"));
    let handler_class = get_handler_class_by_type(&handler_type)?;
    let definition = Definition::new(Some(handler_class), PhpArray::new());

    if value(handler, "include_stacktraces").is_truthy() || isset(handler, "base_path") {
        let configurator = Definition::new(
            Some(FORMATTER_CONFIGURATOR),
            PhpArray::list([
                value(handler, "include_stacktraces"),
                value(handler, "base_path"),
            ]),
        );
        definition.set_configurator(Value::Array(PhpArray::list([
            configurator.to_value(),
            Value::from("__invoke"),
        ])));
    }

    let mut process_psr_3_messages = value(handler, "process_psr_3_messages")
        .as_array()
        .cloned()
        .unwrap_or_default();
    if get_key(&process_psr_3_messages, "enabled").is_null() {
        process_psr_3_messages.insert(
            "enabled",
            Value::Bool(!isset(handler, "handler") && !value(handler, "members").is_truthy()),
        );
    }

    if get_key(&process_psr_3_messages, "enabled").is_truthy()
        && method_exists(&classes, handler_class, "pushProcessor")
    {
        let processor_id = build_psr_log_message_processor(container, process_psr_3_messages)?;
        definition.add_method_call(
            "pushProcessor",
            PhpArray::list([Value::from(Reference::new(&processor_id))]),
            false,
        )?;
    }

    let h = |key: &str| value(handler, key);
    let args = |keys: &[&str]| PhpArray::list(keys.iter().map(|k| h(k)));
    let sub =
        |section: &str, key: &str| get(handler, section).map_or(Value::Null, |s| value(s, key));
    let sub_isset = |section: &str, key: &str| get(handler, section).is_some_and(|s| isset(s, key));

    match handler_type.as_str() {
        "stream" => {
            definition.set_arguments(args(&[
                "path",
                "level",
                "bubble",
                "file_permission",
                "use_locking",
            ]));
        }

        "console" => {
            let verbosity_levels = h("verbosity_levels");
            definition.set_arguments(PhpArray::list([
                Value::Null,
                h("bubble"),
                if verbosity_levels.is_null() {
                    Value::Array(PhpArray::new())
                } else {
                    verbosity_levels
                },
                h("console_formatter_options"),
                h("interactive_only"),
            ]));
            definition.add_tag("kernel.event_subscriber", PhpArray::new());
        }

        "chromephp" | "firephp" => {
            definition.set_arguments(args(&["level", "bubble"]));
            definition.add_tag(
                "kernel.event_listener",
                tag_attributes(&[("event", "kernel.response"), ("method", "onKernelResponse")]),
            );
        }

        "gelf" => {
            let publisher = if sub_isset("publisher", "id") {
                Value::from(Reference::new(string(&sub("publisher", "id"))))
            } else if class_exists(&classes, "Gelf\\Transport\\UdpTransport") {
                let transport = Definition::new(
                    Some("Gelf\\Transport\\UdpTransport"),
                    PhpArray::list([
                        sub("publisher", "hostname"),
                        sub("publisher", "port"),
                        sub("publisher", "chunk_size"),
                    ]),
                );
                transport.set_public(false);

                if sub_isset("publisher", "encoder") {
                    let encoder = sub("publisher", "encoder");
                    let encoder_class = if is_string(&encoder, "compressed_json") {
                        "Gelf\\Encoder\\CompressedJsonEncoder"
                    } else if is_string(&encoder, "json") {
                        "Gelf\\Encoder\\JsonEncoder"
                    } else {
                        return Err(php_error(
                            "RuntimeException",
                            "The gelf message encoder must be either \"compressed_json\" or \"json\".",
                        ));
                    };

                    let encoder = Definition::new(Some(encoder_class), PhpArray::new());
                    encoder.set_public(false);

                    transport.add_method_call(
                        "setMessageEncoder",
                        PhpArray::list([encoder.to_value()]),
                        false,
                    )?;
                }

                let publisher = Definition::new(Some("Gelf\\Publisher"), PhpArray::new());
                publisher.add_method_call(
                    "addTransport",
                    PhpArray::list([transport.to_value()]),
                    false,
                )?;
                publisher.set_public(false);
                publisher.to_value()
            } else {
                return Err(php_error(
                    "RuntimeException",
                    "The gelf handler requires the graylog2/gelf-php package to be installed.",
                ));
            };

            definition.set_arguments(PhpArray::list([publisher, h("level"), h("bubble")]));
        }

        "mongodb" => {
            if !class_exists(&classes, "MongoDB\\Client") {
                return Err(php_error(
                    "RuntimeException",
                    "The \"mongodb\" handler requires the mongodb/mongodb package to be installed.",
                ));
            }

            let client = if sub_isset("mongodb", "id") {
                Value::from(Reference::new(string(&sub("mongodb", "id"))))
            } else {
                let mut uri_options = PhpArray::new();
                uri_options.insert("appname", Value::from("monolog-bundle"));

                if sub_isset("mongodb", "username") {
                    uri_options.insert("username", sub("mongodb", "username"));
                }

                if sub_isset("mongodb", "password") {
                    uri_options.insert("password", sub("mongodb", "password"));
                }

                Definition::new(
                    Some("MongoDB\\Client"),
                    PhpArray::list([sub("mongodb", "uri"), Value::Array(uri_options)]),
                )
                .to_value()
            };

            definition.set_arguments(PhpArray::list([
                client,
                sub("mongodb", "database"),
                sub("mongodb", "collection"),
                h("level"),
                h("bubble"),
            ]));

            if empty(handler, "formatter") {
                let formatter = Definition::new(
                    Some("Monolog\\Formatter\\MongoDBFormatter"),
                    PhpArray::new(),
                );
                definition.add_method_call(
                    "setFormatter",
                    PhpArray::list([formatter.to_value()]),
                    false,
                )?;
            }
        }

        "elastica" | "elastic_search" => {
            let client = if sub_isset("elasticsearch", "id") {
                Value::from(Reference::new(string(&sub("elasticsearch", "id"))))
            } else {
                let user_and_password =
                    sub_isset("elasticsearch", "user") && sub_isset("elasticsearch", "password");
                let mut client_arguments = PhpArray::new();
                let client = if handler_type == "elastic_search" {
                    // v8 has a new Elastic\ prefix
                    let client = Definition::new(
                        Some(
                            if class_exists(&classes, "Elastic\\Elasticsearch\\Client") {
                                "Elastic\\Elasticsearch\\Client"
                            } else {
                                "Elasticsearch\\Client"
                            },
                        ),
                        PhpArray::new(),
                    );
                    let factory = if class_exists(&classes, "Elastic\\Elasticsearch\\ClientBuilder")
                    {
                        "Elastic\\Elasticsearch\\ClientBuilder"
                    } else {
                        "Elasticsearch\\ClientBuilder"
                    };
                    client.set_factory(Value::Array(PhpArray::list([
                        Value::from(factory),
                        Value::from("fromConfig"),
                    ])));
                    let hosts = sub("elasticsearch", "hosts");
                    client_arguments.insert(
                        "hosts",
                        if hosts.is_null() {
                            Value::Array(PhpArray::list([sub("elasticsearch", "host")]))
                        } else {
                            hosts
                        },
                    );

                    if user_and_password {
                        client_arguments.insert(
                            "basicAuthentication",
                            Value::Array(PhpArray::list([
                                sub("elasticsearch", "user"),
                                sub("elasticsearch", "password"),
                            ])),
                        );
                    }
                    client
                } else {
                    let client = Definition::new(Some("Elastica\\Client"), PhpArray::new());

                    if sub_isset("elasticsearch", "hosts") {
                        client_arguments.insert("hosts", sub("elasticsearch", "hosts"));
                    } else {
                        client_arguments.insert("host", sub("elasticsearch", "host"));
                        client_arguments.insert("port", sub("elasticsearch", "port"));
                    }
                    client_arguments.insert("transport", sub("elasticsearch", "transport"));

                    if user_and_password {
                        let credentials = [
                            php_string(&sub("elasticsearch", "user")),
                            b":".to_vec(),
                            php_string(&sub("elasticsearch", "password")),
                        ]
                        .concat();
                        let mut headers = PhpArray::new();
                        headers.insert(
                            "Authorization",
                            Value::from(format!("Basic {}", STANDARD.encode(credentials))),
                        );
                        client_arguments.insert("headers", Value::Array(headers));
                    }
                    client
                };

                client.set_arguments(PhpArray::list([Value::Array(client_arguments)]));

                client.set_public(false);
                client.to_value()
            };

            // elastica handler definition
            let mut options = PhpArray::new();
            options.insert("index", h("index"));
            options.insert("type", h("document_type"));
            options.insert("ignore_error", h("ignore_error"));
            definition.set_arguments(PhpArray::list([
                client,
                Value::Array(options),
                h("level"),
                h("bubble"),
            ]));
        }

        "telegram" => {
            definition.set_arguments(args(&[
                "token",
                "channel",
                "level",
                "bubble",
                "parse_mode",
                "disable_webpage_preview",
                "disable_notification",
                "split_long_messages",
                "delay_between_messages",
                "topic",
            ]));
        }

        "redis" | "predis" => {
            let client_id = if sub_isset("redis", "id") {
                string(&sub("redis", "id"))
            } else if handler_type == "redis" {
                if !class_exists(&classes, "Redis") {
                    return Err(php_error(
                        "RuntimeException",
                        "The \\Redis class is not available.",
                    ));
                }

                let client = Definition::new(Some("Redis"), PhpArray::new());
                client.add_method_call(
                    "connect",
                    PhpArray::list([sub("redis", "host"), sub("redis", "port")]),
                    false,
                )?;
                client.add_method_call(
                    "auth",
                    PhpArray::list([sub("redis", "password")]),
                    false,
                )?;
                client.add_method_call(
                    "select",
                    PhpArray::list([sub("redis", "database")]),
                    false,
                )?;
                client.set_public(false);
                let client_id = uniqid("monolog.redis.client.");
                container.set_definition(&client_id, client)?;
                client_id
            } else {
                if !class_exists(&classes, "Predis\\Client") {
                    return Err(php_error(
                        "RuntimeException",
                        "The \\Predis\\Client class is not available.",
                    ));
                }

                let client = Definition::new(Some("Predis\\Client"), PhpArray::new());
                client.set_arguments(PhpArray::list([sub("redis", "host")]));
                client.set_public(false);

                let client_id = uniqid("monolog.predis.client.");
                container.set_definition(&client_id, client)?;
                client_id
            };
            definition.set_arguments(PhpArray::list([
                Value::from(Reference::new(&client_id)),
                sub("redis", "key_name"),
                h("level"),
                h("bubble"),
            ]));
        }

        "rotating_file" => {
            definition.set_arguments(args(&[
                "path",
                "max_files",
                "level",
                "bubble",
                "file_permission",
                "use_locking",
            ]));
            definition.add_method_call(
                "setFilenameFormat",
                args(&["filename_format", "date_format"]),
                false,
            )?;
        }

        "fingers_crossed" => {
            let nested_handler_id = get_handler_id(&string(&h("handler")));
            state.mark_nested_handler(&nested_handler_id);

            let mut activation = Definition::new(
                Some(ERROR_LEVEL_ACTIVATION_STRATEGY),
                PhpArray::list([h("action_level")]),
            )
            .to_value();

            if isset(handler, "activation_strategy") {
                activation = Value::from(Reference::new(string(&h("activation_strategy"))));
            } else if !empty(handler, "excluded_http_codes") {
                let activation_def = Definition::new(
                    Some(HTTP_CODE_ACTIVATION_STRATEGY),
                    PhpArray::list([
                        Value::from(Reference::new("request_stack")),
                        h("excluded_http_codes"),
                        activation,
                    ]),
                );
                let strategy_id = format!("{handler_id}.http_code_strategy");
                container.set_definition(&strategy_id, activation_def)?;
                activation = Value::from(Reference::new(&strategy_id));
            }

            definition.set_arguments(PhpArray::list([
                Value::from(Reference::new(&nested_handler_id)),
                activation,
                h("buffer_size"),
                h("bubble"),
                h("stop_buffering"),
                h("passthru_level"),
            ]));
        }

        "filter" => {
            let nested_handler_id = get_handler_id(&string(&h("handler")));
            state.mark_nested_handler(&nested_handler_id);
            let min_level_or_list = if empty(handler, "accepted_levels") {
                h("min_level")
            } else {
                h("accepted_levels")
            };

            definition.set_arguments(PhpArray::list([
                Value::from(Reference::new(&nested_handler_id)),
                min_level_or_list,
                h("max_level"),
                h("bubble"),
            ]));
        }

        "buffer" => {
            let nested_handler_id = get_handler_id(&string(&h("handler")));
            state.mark_nested_handler(&nested_handler_id);

            definition.set_arguments(PhpArray::list([
                Value::from(Reference::new(&nested_handler_id)),
                h("buffer_size"),
                h("level"),
                h("bubble"),
                h("flush_on_overflow"),
            ]));
        }

        "deduplication" => {
            let nested_handler_id = get_handler_id(&string(&h("handler")));
            state.mark_nested_handler(&nested_handler_id);
            let store = h("store");
            let store = if store.is_null() {
                Value::from(format!(
                    "%kernel.cache_dir%/monolog_dedup_{}",
                    sha1(handler_id.as_bytes())
                ))
            } else {
                store
            };

            definition.set_arguments(PhpArray::list([
                Value::from(Reference::new(&nested_handler_id)),
                store,
                h("deduplication_level"),
                h("time"),
                h("bubble"),
            ]));
        }

        "group" | "whatfailuregroup" | "fallbackgroup" => {
            let mut references = PhpArray::new();
            let members = h("members");
            for nested_handler in members.as_array().into_iter().flat_map(PhpArray::values) {
                let nested_handler = string(nested_handler);
                if state.disabled_handlers.contains(&nested_handler) {
                    // a disabled handler is not registered as a service, skip it
                    continue;
                }
                let nested_handler_id = get_handler_id(&nested_handler);
                state.mark_nested_handler(&nested_handler_id);
                let _ = references.push(Value::from(Reference::new(&nested_handler_id)));
            }

            definition.set_arguments(PhpArray::list([Value::Array(references), h("bubble")]));
        }

        "syslog" => {
            definition.set_arguments(args(&["ident", "facility", "level", "bubble", "logopts"]));
        }

        "syslogudp" => {
            let ident = h("ident");
            definition.set_arguments(PhpArray::list([
                h("host"),
                h("port"),
                h("facility"),
                h("level"),
                h("bubble"),
                if ident.is_truthy() {
                    ident
                } else {
                    Value::from("php")
                },
                h("rfc"),
            ]));
        }

        "native_mailer" => {
            definition.set_arguments(args(&[
                "to_email",
                "subject",
                "from_email",
                "level",
                "bubble",
            ]));
            if !empty(handler, "headers") {
                definition.add_method_call("addHeader", PhpArray::list([h("headers")]), false)?;
            }
            if !empty(handler, "parameters") {
                definition.add_method_call(
                    "addParameter",
                    PhpArray::list([h("parameters")]),
                    false,
                )?;
            }
        }

        "symfony_mailer" => {
            let mailer = h("mailer");
            let mailer = if mailer.is_truthy() {
                string(&mailer)
            } else {
                "mailer.mailer".to_owned()
            };
            let prototype = if isset(handler, "email_prototype") {
                let id = Value::from(Reference::new(string(&sub("email_prototype", "id"))));
                if get(handler, "email_prototype").is_some_and(|p| !empty(p, "method")) {
                    Value::Array(PhpArray::list([id, sub("email_prototype", "method")]))
                } else {
                    id
                }
            } else {
                let prototype =
                    Definition::new(Some("Symfony\\Component\\Mime\\Email"), PhpArray::new());
                prototype.set_public(false);
                prototype.add_method_call("from", PhpArray::list([h("from_email")]), false)?;
                prototype.add_method_call(
                    "to",
                    h("to_email").as_array().cloned().unwrap_or_default(),
                    false,
                )?;
                prototype.add_method_call("subject", PhpArray::list([h("subject")]), false)?;
                prototype.to_value()
            };
            definition.set_arguments(PhpArray::list([
                Value::from(Reference::new(&mailer)),
                prototype,
                h("level"),
                h("bubble"),
            ]));
        }

        "socket" => {
            definition.set_arguments(args(&["connection_string", "level", "bubble"]));
            add_timeouts(&definition, handler)?;
            if isset(handler, "persistent") {
                definition.add_method_call(
                    "setPersistent",
                    PhpArray::list([h("persistent")]),
                    false,
                )?;
            }
        }

        "pushover" => {
            definition.set_arguments(args(&["token", "user", "title", "level", "bubble"]));
            add_timeouts(&definition, handler)?;
        }

        "slack" => {
            definition.set_arguments(args(&[
                "token",
                "channel",
                "bot_name",
                "use_attachment",
                "icon_emoji",
                "level",
                "bubble",
                "use_short_attachment",
                "include_extra",
                "exclude_fields",
            ]));
            add_timeouts(&definition, handler)?;
        }

        "slackwebhook" => {
            definition.set_arguments(args(&[
                "webhook_url",
                "channel",
                "bot_name",
                "use_attachment",
                "icon_emoji",
                "use_short_attachment",
                "include_extra",
                "level",
                "bubble",
                "exclude_fields",
            ]));
        }

        "cube" => {
            definition.set_arguments(args(&["url", "level", "bubble"]));
        }

        "amqp" => {
            definition.set_arguments(PhpArray::list([
                Value::from(Reference::new(string(&h("exchange")))),
                h("exchange_name"),
                h("level"),
                h("bubble"),
            ]));
        }

        "error_log" => {
            definition.set_arguments(args(&[
                "message_type",
                "level",
                "bubble",
                "expand_newlines",
            ]));
        }

        "loggly" => {
            definition.set_arguments(args(&["token", "level", "bubble"]));
            if !empty(handler, "tags") {
                let tags: Vec<Vec<u8>> = h("tags")
                    .as_array()
                    .into_iter()
                    .flat_map(PhpArray::values)
                    .map(php_string)
                    .collect();
                definition.add_method_call(
                    "setTag",
                    PhpArray::list([Value::String(PhpString::from(tags.join(&b","[..])))]),
                    false,
                )?;
            }
        }

        "logentries" => {
            definition.set_arguments(args(&["token", "use_ssl", "level", "bubble"]));
            add_timeouts(&definition, handler)?;
        }

        "insightops" => {
            let region = h("region");
            definition.set_arguments(PhpArray::list([
                h("token"),
                if region.is_truthy() {
                    region
                } else {
                    Value::from("us")
                },
                h("use_ssl"),
                h("level"),
                h("bubble"),
            ]));
        }

        "flowdock" => {
            definition.set_arguments(args(&["token", "level", "bubble"]));

            if empty(handler, "formatter") {
                let formatter = Definition::new(
                    Some("Monolog\\Formatter\\FlowdockFormatter"),
                    args(&["source", "from_email"]),
                );
                let formatter_id = format!(
                    "monolog.flowdock.formatter.{}",
                    sha1(
                        &[
                            php_string(&h("source")),
                            b"|".to_vec(),
                            php_string(&h("from_email"))
                        ]
                        .concat()
                    )
                );
                formatter.set_public(false);
                container.set_definition(&formatter_id, formatter)?;

                definition.add_method_call(
                    "setFormatter",
                    PhpArray::list([Value::from(Reference::new(&formatter_id))]),
                    false,
                )?;
            }
        }

        "rollbar" => {
            let rollbar_id = if empty(handler, "id") {
                let config = h("config");
                let mut config = if config.is_truthy() {
                    config
                } else {
                    Value::Array(PhpArray::new())
                };
                if let Value::Array(config) = &mut config {
                    config.insert("access_token", h("token"));
                }
                let json = encode(&config, 0, 512)
                    .ok()
                    .and_then(|encoded| encoded.json)
                    .unwrap_or_default();
                let rollbar =
                    Definition::new(Some("Rollbar\\RollbarLogger"), PhpArray::list([config]));
                let rollbar_id = format!("monolog.rollbar.notifier.{}", sha1(json.as_bytes()));
                rollbar.set_public(false);
                container.set_definition(&rollbar_id, rollbar)?;
                rollbar_id
            } else {
                string(&h("id"))
            };

            definition.set_arguments(PhpArray::list([
                Value::from(Reference::new(&rollbar_id)),
                h("level"),
                h("bubble"),
            ]));
        }

        "newrelic" => {
            definition.set_arguments(args(&["level", "bubble", "app_name"]));
        }

        "server_log" => {
            definition.set_arguments(args(&["host", "level", "bubble"]));
        }

        "sampling" => {
            let nested_handler_id = get_handler_id(&string(&h("handler")));
            state.mark_nested_handler(&nested_handler_id);

            definition.set_arguments(PhpArray::list([
                Value::from(Reference::new(&nested_handler_id)),
                h("factor"),
            ]));
        }

        // Handlers using the constructor of AbstractHandler without adding their own arguments
        "browser_console" | "test" | "null" | "noop" => {
            definition.set_arguments(args(&["level", "bubble"]));
        }

        _ => {
            let null_warning = if handler_type.is_empty() {
                ", if you meant to define a null handler in a yaml config, make sure you quote \"null\" so it does not get converted to a php null"
            } else {
                ""
            };

            return Err(php_error(
                "InvalidArgumentException",
                &format!(
                    "Invalid handler type \"{handler_type}\" given for handler \"{name}\".{null_warning}"
                ),
            ));
        }
    }

    if !empty(handler, "nested") && matches!(get(handler, "nested"), Some(Value::Bool(true))) {
        state.mark_nested_handler(&handler_id);
    }

    if !empty(handler, "formatter") {
        definition.add_method_call(
            "setFormatter",
            PhpArray::list([Value::from(Reference::new(string(&h("formatter"))))]),
            false,
        )?;
    }

    if !state.nested_handlers.contains(&handler_id)
        && is_subclass_of(&classes, handler_class, RESETTABLE_INTERFACE)
    {
        definition.add_tag("kernel.reset", tag_attributes(&[("method", "reset")]));
    }

    // All handlers (including nested ones) are tagged so the handler manager can close them
    // on kernel shutdown. Unlike "kernel.reset", nested handlers must be closed too, as they
    // hold resources that are not released when their wrapper handler is reset.
    definition.add_tag("monolog.handler", PhpArray::new());

    container.set_definition(&handler_id, definition)?;

    Ok(handler_id)
}

/// The `setTimeout` and `setConnectionTimeout` calls of the socket-based
/// handlers.
fn add_timeouts(definition: &Definition, handler: &Value) -> Result<()> {
    if isset(handler, "timeout") {
        definition.add_method_call(
            "setTimeout",
            PhpArray::list([value(handler, "timeout")]),
            false,
        )?;
    }
    if isset(handler, "connection_timeout") {
        definition.add_method_call(
            "setConnectionTimeout",
            PhpArray::list([value(handler, "connection_timeout")]),
            false,
        )?;
    }
    Ok(())
}

/// `getHandlerId($name)`.
fn get_handler_id(name: &str) -> String {
    format!("monolog.handler.{name}")
}

/// `getHandlerClassByType($handlerType)`.
pub fn get_handler_class_by_type(handler_type: &str) -> Result<&'static str> {
    Ok(match handler_type {
        "stream" => "Monolog\\Handler\\StreamHandler",
        "console" => "Symfony\\Bridge\\Monolog\\Handler\\ConsoleHandler",
        "group" => "Monolog\\Handler\\GroupHandler",
        "buffer" => "Monolog\\Handler\\BufferHandler",
        "deduplication" => "Monolog\\Handler\\DeduplicationHandler",
        "rotating_file" => "Monolog\\Handler\\RotatingFileHandler",
        "syslog" => "Monolog\\Handler\\SyslogHandler",
        "syslogudp" => "Monolog\\Handler\\SyslogUdpHandler",
        "null" => "Monolog\\Handler\\NullHandler",
        "test" => "Monolog\\Handler\\TestHandler",
        "gelf" => "Monolog\\Handler\\GelfHandler",
        "rollbar" => "Monolog\\Handler\\RollbarHandler",
        "flowdock" => "Monolog\\Handler\\FlowdockHandler",
        "browser_console" => "Monolog\\Handler\\BrowserConsoleHandler",
        "firephp" => "Symfony\\Bridge\\Monolog\\Handler\\FirePHPHandler",
        "chromephp" => "Symfony\\Bridge\\Monolog\\Handler\\ChromePhpHandler",
        "native_mailer" => "Monolog\\Handler\\NativeMailerHandler",
        "symfony_mailer" => "Symfony\\Bridge\\Monolog\\Handler\\MailerHandler",
        "socket" => "Monolog\\Handler\\SocketHandler",
        "pushover" => "Monolog\\Handler\\PushoverHandler",
        "newrelic" => "Monolog\\Handler\\NewRelicHandler",
        "slack" => "Monolog\\Handler\\SlackHandler",
        "slackwebhook" => "Monolog\\Handler\\SlackWebhookHandler",
        "cube" => "Monolog\\Handler\\CubeHandler",
        "amqp" => "Monolog\\Handler\\AmqpHandler",
        "error_log" => "Monolog\\Handler\\ErrorLogHandler",
        "loggly" => "Monolog\\Handler\\LogglyHandler",
        "logentries" => "Monolog\\Handler\\LogEntriesHandler",
        "whatfailuregroup" => "Monolog\\Handler\\WhatFailureGroupHandler",
        "fingers_crossed" => "Monolog\\Handler\\FingersCrossedHandler",
        "filter" => "Monolog\\Handler\\FilterHandler",
        "mongodb" => "Monolog\\Handler\\MongoDBHandler",
        "telegram" => "Monolog\\Handler\\TelegramBotHandler",
        "server_log" => "Symfony\\Bridge\\Monolog\\Handler\\ServerLogHandler",
        "redis" | "predis" => "Monolog\\Handler\\RedisHandler",
        "insightops" => "Monolog\\Handler\\InsightOpsHandler",
        "sampling" => "Monolog\\Handler\\SamplingHandler",
        "elastica" => "Monolog\\Handler\\ElasticaHandler",
        "elastic_search" => "Monolog\\Handler\\ElasticsearchHandler",
        "fallbackgroup" => "Monolog\\Handler\\FallbackGroupHandler",
        "noop" => "Monolog\\Handler\\NoopHandler",
        _ => {
            return Err(php_error(
                "InvalidArgumentException",
                &format!("There is no handler class defined for handler \"{handler_type}\"."),
            ));
        }
    })
}

/// `buildPsrLogMessageProcessor($container, $processorOptions)`.
fn build_psr_log_message_processor(
    container: &mut ContainerBuilder,
    mut processor_options: PhpArray,
) -> Result<String> {
    let mut processor_id = "monolog.processor.psr_log_message".to_owned();
    let mut processor_arguments = PhpArray::new();

    processor_options.remove(&Key::from("enabled"));

    if !processor_options.is_empty() {
        let date_format = get_key(&processor_options, "date_format");
        let remove = get_key(&processor_options, "remove_used_context_fields");
        processor_arguments = PhpArray::list([
            date_format,
            if remove.is_null() {
                Value::Bool(false)
            } else {
                remove
            },
        ]);
        processor_id.push('.');
        processor_id.push_str(&ContainerBuilder::hash(&Value::Array(
            processor_arguments.clone(),
        )));
    }

    if !container.has_definition(&processor_id) {
        let processor = Definition::new(Some(PSR_LOG_MESSAGE_PROCESSOR), PhpArray::new());
        processor.set_public(false);
        processor.set_arguments(processor_arguments);
        container.set_definition(&processor_id, processor)?;
    }

    Ok(processor_id)
}

/// The `AsMonologProcessor` configurator: `function (ChildDefinition
/// $definition, AsMonologProcessor $attribute, \Reflector $reflector)`.
fn as_monolog_processor_configurator() -> (AttributeConfigurator, AttributeConfiguratorReflector) {
    (
        Arc::new(|definition, attribute, reflector| {
            let mut tag_attributes = as_monolog_processor_vars(attribute)?;
            if let Reflector::Method { class, method } = reflector {
                if isset(&Value::Array(tag_attributes.clone()), "method") {
                    return Err(php_error(
                        "LogicException",
                        &format!(
                            "AsMonologProcessor attribute cannot declare a method on \"{}::{}()\".",
                            class.name, method.name
                        ),
                    ));
                }

                tag_attributes.insert("method", Value::from(method.name.as_str()));
            }

            definition.add_tag("monolog.processor", tag_attributes);
            Ok(())
        }),
        AttributeConfiguratorReflector::Typed(vec!["Reflector".to_owned()]),
    )
}

/// `get_object_vars(new AsMonologProcessor(...$arguments))`: `channel`,
/// `handler` and `method` (`?string`) and `priority` (`?int`), `null`
/// when not given. The constructor coerces as a call without
/// `strict_types` does.
fn as_monolog_processor_vars(attribute: &AttributeMetadata) -> Result<PhpArray> {
    let mut vars = PhpArray::new();
    for (position, name) in ["channel", "handler", "method", "priority"]
        .iter()
        .enumerate()
    {
        let argument = attribute
            .arguments
            .get(&Key::from(*name))
            .or_else(|| attribute.arguments.get(&Key::Int(int_key(position))))
            .cloned()
            .unwrap_or(Value::Null);
        let argument = match (*name, argument) {
            (_, Value::Null) => Value::Null,
            ("priority", Value::Int(i)) => Value::Int(i),
            ("priority", Value::String(s)) => match str::from_utf8(s.as_bytes())
                .ok()
                .and_then(|s| s.parse::<i64>().ok())
            {
                Some(i) => Value::Int(i),
                None => return Err(attribute_type_error(position, name, "?int")),
            },
            ("priority", _) => return Err(attribute_type_error(position, name, "?int")),
            (_, Value::String(s)) => Value::String(s),
            (_, Value::Int(i)) => Value::from(i.to_string()),
            _ => return Err(attribute_type_error(position, name, "?string")),
        };
        vars.insert(*name, argument);
    }
    Ok(vars)
}

fn attribute_type_error(position: usize, name: &str, type_: &str) -> Error {
    php_error(
        "TypeError",
        &format!(
            "{AS_MONOLOG_PROCESSOR}::__construct(): Argument #{} (${name}) must be of type {type_}",
            position + 1
        ),
    )
}

fn int_key(position: usize) -> i64 {
    i64::try_from(position).unwrap_or(i64::MAX)
}

/// `['channel' => $attribute->channel]`, and `'argument' =>
/// $reflector->getName()` for a parameter.
fn channel_tag(attribute: &AttributeMetadata, argument: Option<&str>) -> PhpArray {
    let channel = attribute
        .arguments
        .get(&Key::from("channel"))
        .or_else(|| attribute.arguments.get(&Key::Int(0)))
        .cloned()
        .unwrap_or(Value::Null);
    let mut tag = PhpArray::new();
    tag.insert("channel", channel);
    if let Some(argument) = argument {
        tag.insert("argument", Value::from(argument));
    }
    tag
}

/// Tag attributes from string pairs.
fn tag_attributes(pairs: &[(&str, &str)]) -> PhpArray {
    let mut attributes = PhpArray::new();
    for (name, v) in pairs {
        attributes.insert(*name, Value::from(*v));
    }
    attributes
}

/// `uniqid($prefix, true)`: the prefix, 14 hex digits of the time and a
/// random fraction; only for the ids of Redis clients, which nothing
/// reads back.
fn uniqid(prefix: &str) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!(
        "{prefix}{:08x}{:05x}.{:08}",
        now.as_secs(),
        now.subsec_micros(),
        now.subsec_nanos() % 100_000_000
    )
}

/// `sha1($data)`, in lower-case hex.
fn sha1(data: &[u8]) -> String {
    Sha1::digest(data)
        .iter()
        .fold(String::with_capacity(40), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// A global PHP exception (`\RuntimeException`, ...).
fn php_error(class: &str, message: &str) -> Error {
    Error::new(ErrorKind::Other(class.to_owned()), message)
}

/// `class_exists($class)`.
fn class_exists(classes: &ClassRegistry, class: &str) -> bool {
    classes
        .class(class)
        .is_some_and(|c| matches!(c.kind, ClassKind::Class))
}

/// `interface_exists($interface)`.
fn interface_exists(classes: &ClassRegistry, interface: &str) -> bool {
    classes
        .class(interface)
        .is_some_and(|c| matches!(c.kind, ClassKind::Interface))
}

/// `method_exists($class, $method)`.
fn method_exists(classes: &ClassRegistry, class: &str, method: &str) -> bool {
    classes
        .class(class)
        .is_some_and(|c| classes.find_method(&c, method).is_some())
}

/// `is_subclass_of($class, $parent)`.
fn is_subclass_of(classes: &ClassRegistry, class: &str, parent: &str) -> bool {
    classes.class(class).is_some()
        && !class.eq_ignore_ascii_case(parent)
        && classes.is_a(class, parent)
}

/// `$array[$key]` (`null` when it is missing).
fn value(array: &Value, key: &str) -> Value {
    get(array, key).cloned().unwrap_or(Value::Null)
}

/// `$array[$key]` of a `PhpArray` (`null` when it is missing).
fn get_key(array: &PhpArray, key: &str) -> Value {
    array.get(&Key::from(key)).cloned().unwrap_or(Value::Null)
}

/// `$value === $expected` for a string.
fn is_string(v: &Value, expected: &str) -> bool {
    matches!(v, Value::String(s) if s.as_bytes() == expected.as_bytes())
}

/// `(int) $value` for an integer node.
const fn int(v: &Value) -> i64 {
    match v {
        Value::Int(i) => *i,
        _ => 0,
    }
}

/// `(string) $value`, as bytes.
fn php_string(v: &Value) -> Vec<u8> {
    v.to_php_string_or_stringable()
        .map_or_else(Vec::new, |s| s.as_bytes().to_vec())
}

/// `(string) $value`.
fn string(v: &Value) -> String {
    String::from_utf8_lossy(&php_string(v)).into_owned()
}

/// An array key as a string.
fn key_string(key: &Key) -> String {
    String::from_utf8_lossy(&key.bytes()).into_owned()
}

impl ExtensionInterface for MonologExtension {
    fn class(&self) -> &str {
        CLASS
    }

    /// `load($configs, $container)`.
    fn load(&self, configs: &[PhpArray], container: &mut ContainerBuilder) -> Result<()> {
        with_shared(container, |shared| self.load_shared(configs, shared))
    }

    /// `getAlias()`: "monolog", by the naming convention.
    fn get_alias(&self) -> String {
        "monolog".to_owned()
    }

    fn is_extension(&self) -> bool {
        true
    }

    fn get_processed_configs(&self) -> Option<Vec<PhpArray>> {
        Some(self.base.get_processed_configs())
    }

    fn get_configuration_class(
        &self,
        _config: &[PhpArray],
        _container: &mut ContainerBuilder,
    ) -> Option<String> {
        Some(configuration::CLASS.to_owned())
    }

    /// `getConfiguration($config, $container)`: the bundle's
    /// [`Configuration`], whose constructor needs no argument.
    fn get_configuration(
        &self,
        _config: &[PhpArray],
        _container: &ContainerBuilder,
    ) -> Option<Box<dyn ConfigurationInterface>> {
        Some(Box::new(Configuration::new()))
    }
}
