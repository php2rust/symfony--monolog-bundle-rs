//! Port of Symfony\Bundle\MonologBundle\DependencyInjection\Compiler\LoggerChannelPass:
//! replaces the logger with a channel logger for tagged services, creates
//! the additional channels, and wires the handlers to their channels.
//!
//! Symfony source copyright (c) Fabien Potencier; distributed under MIT.
//!
//! Upstream: symfony/monolog-bundle src/DependencyInjection/Compiler/LoggerChannelPass.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_dependency_injection::argument::BoundArgument;
use symfony_dependency_injection::compiler::CompilerPassInterface;
use symfony_dependency_injection::{
    ContainerBuilder, Definition, Error, ErrorKind, Index, Reference, Result,
};

/// `LoggerInterface::class`.
const LOGGER_INTERFACE: &str = "Psr\\Log\\LoggerInterface";

/// `class LoggerChannelPass implements CompilerPassInterface`.
#[derive(Debug, Clone, Default)]
pub struct LoggerChannelPass;

impl LoggerChannelPass {
    /// `LoggerChannelPass::class`.
    pub const CLASS: &'static str =
        "Symfony\\Bundle\\MonologBundle\\DependencyInjection\\Compiler\\LoggerChannelPass";

    /// `new LoggerChannelPass()`.
    pub const fn new() -> Self {
        Self
    }

    /// `processChannels($configuration, $createdLoggers)`: the channels a
    /// handler logs, from its `channels` configuration (`null` for all).
    pub fn process_channels(configuration: &Value, created_loggers: &[String]) -> Vec<String> {
        let Value::Array(configuration) = configuration else {
            return created_loggers.to_vec();
        };
        let elements: Vec<String> = match configuration.get(&Key::from("elements")) {
            Some(Value::Array(elements)) => elements.values().map(string).collect(),
            _ => Vec::new(),
        };

        if matches!(configuration.get(&Key::from("type")), Some(Value::String(t)) if t.as_bytes() == b"inclusive")
        {
            return if elements.is_empty() {
                created_loggers.to_vec()
            } else {
                elements
            };
        }

        // array_diff($createdLoggers, $configuration['elements'])
        created_loggers
            .iter()
            .filter(|logger| !elements.contains(logger))
            .cloned()
            .collect()
    }

    /// `createLogger($channel, $loggerId, $container, $createdLoggers)`:
    /// a new logger from `monolog.logger_prototype`.
    fn create_logger(
        channel: &str,
        logger_id: &str,
        container: &mut ContainerBuilder,
        created_loggers: &mut Vec<String>,
    ) -> Result<()> {
        if !created_loggers.iter().any(|c| c == channel) {
            let logger = Definition::child("monolog.logger_prototype");
            logger.replace_argument(0, channel)?;
            logger.add_tag("monolog.channel_logger", PhpArray::new());
            container.set_definition(logger_id, logger)?;
            created_loggers.push(channel.to_owned());
        }

        container.register_alias_for_argument(
            logger_id,
            LOGGER_INTERFACE,
            Some(&format!("{channel}.logger")),
            Some(channel),
        )?;
        Ok(())
    }

    /// `changeReference($reference, $serviceId)`: a copy of the reference
    /// to another service.
    fn change_reference(reference: &Reference, service_id: &str) -> Reference {
        Reference::with_behavior(service_id, reference.invalid_behavior())
    }

    /// `bindLogger($definition, $bindingKey, $loggerId)`: binds the
    /// channel logger, marked as used so it is not reported as an unused
    /// binding.
    fn bind_logger(definition: &Definition, binding_key: &str, logger_id: &str) {
        let binding = BoundArgument::new(Value::from(Reference::new(logger_id)), true, 0, None);

        let mut values = binding.values();
        values.insert(Key::Int(2), Value::Bool(true));
        binding.set_values(&values);

        let mut bindings = definition.bindings();
        bindings.insert(Key::from(binding_key), binding.to_value());
        definition.set_bindings(&bindings);
    }
}

/// `(string) $value` for a channel name.
fn string(value: &Value) -> String {
    String::from_utf8_lossy(&value.to_php_string().unwrap_or_default()).into_owned()
}

/// `$argument instanceof Reference && 'logger' === (string) $argument`.
fn is_logger_reference(argument: &Value) -> Option<&Reference> {
    Reference::from_value(argument).filter(|r| r.id() == "logger")
}

impl CompilerPassInterface for LoggerChannelPass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    #[expect(clippy::too_many_lines, reason = "one upstream method")]
    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        if !container.has_definition("monolog.logger") {
            return Ok(());
        }

        let mut created_loggers = vec!["app".to_owned()];

        // create channels necessary for the handlers
        let tagged = container.find_tagged_service_ids("monolog.logger", false)?;
        for (id, tags) in tagged.iter() {
            for tag in tags.values() {
                let channel = tag.as_array().and_then(|t| t.get(&Key::from("channel")));
                let Some(channel) = channel.filter(|c| c.is_truthy()) else {
                    continue;
                };
                if matches!(channel, Value::String(s) if s.as_bytes() == b"app") {
                    continue;
                }

                let resolved_channel =
                    string(&container.get_parameter_bag().resolve_value(channel, &[])?);

                let definition = container.get_definition(id)?;
                let logger_id = format!("monolog.logger.{resolved_channel}");
                Self::create_logger(
                    &resolved_channel,
                    &logger_id,
                    container,
                    &mut created_loggers,
                )?;

                if let Some(argument) = tag
                    .as_array()
                    .and_then(|t| t.get(&Key::from("argument")))
                    .filter(|a| !a.is_null())
                {
                    Self::bind_logger(
                        &definition,
                        &format!("{LOGGER_INTERFACE} ${}", string(argument)),
                        &logger_id,
                    );
                    continue;
                }

                for (index, argument) in definition.arguments().iter() {
                    if let Some(reference) = is_logger_reference(argument) {
                        definition.replace_argument(
                            Index::from(index),
                            Self::change_reference(reference, &logger_id),
                        )?;
                    }
                }

                let mut calls = definition.method_calls();
                let indexes: Vec<Key> = calls.keys().cloned().collect();
                for i in indexes {
                    let Some(Value::Array(call)) = calls.get_mut(&i) else {
                        continue;
                    };
                    let Some(Value::Array(arguments)) = call.get_mut(&Key::Int(1)) else {
                        continue;
                    };
                    let argument_keys: Vec<Key> = arguments.keys().cloned().collect();
                    for index in argument_keys {
                        let changed = arguments
                            .get(&index)
                            .and_then(is_logger_reference)
                            .map(|r| Self::change_reference(r, &logger_id));
                        if let Some(changed) = changed {
                            arguments.insert(index, Value::from(changed));
                        }
                    }
                }
                definition.set_method_calls(&calls)?;

                Self::bind_logger(&definition, LOGGER_INTERFACE, &logger_id);
            }
        }

        // create additional channels
        if let Value::Array(channels) = container.get_parameter("monolog.additional_channels")? {
            for chan in channels.values() {
                let chan = string(chan);
                if chan == "app" {
                    continue;
                }
                let logger_id = format!("monolog.logger.{chan}");
                Self::create_logger(&chan, &logger_id, container, &mut created_loggers)?;
                container.get_definition(&logger_id)?.set_public(true);
            }
        }
        container
            .get_parameter_bag_mut()
            .remove("monolog.additional_channels")?;

        // wire handlers to channels
        if let Value::Array(handlers_to_channels) =
            container.get_parameter("monolog.handlers_to_channels")?
        {
            for (handler, channels) in handlers_to_channels.iter() {
                let handler = String::from_utf8_lossy(&handler.bytes()).into_owned();
                for channel in Self::process_channels(channels, &created_loggers) {
                    let id = if channel == "app" {
                        "monolog.logger".to_owned()
                    } else {
                        format!("monolog.logger.{channel}")
                    };
                    let logger = container.get_definition(&id).map_err(|e| {
                        Error::new(
                            ErrorKind::Other("InvalidArgumentException".to_owned()),
                            format!(
                                "Monolog configuration error: The logging channel \"{channel}\" assigned to the \"{}\" handler does not exist.",
                                handler.get(16..).unwrap_or_default()
                            ),
                        )
                        .with_previous(e)
                    })?;
                    logger.add_method_call(
                        "pushHandler",
                        php_array![Reference::new(handler.as_str())],
                        false,
                    )?;
                }
            }
        }
        Ok(())
    }
}
