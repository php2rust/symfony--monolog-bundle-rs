//! Port of Symfony\Bundle\MonologBundle\DependencyInjection\Compiler\AddProcessorsPass:
//! registers the `monolog.processor` services on their handler, their
//! channel's logger or every channel logger, by priority.
//!
//! Symfony source copyright (c) Fabien Potencier; distributed under MIT.
//!
//! Upstream: symfony/monolog-bundle src/DependencyInjection/Compiler/AddProcessorsPass.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use symfony_dependency_injection::argument::IteratorArgument;
use symfony_dependency_injection::compiler::{
    CompilerPassInterface, find_and_sort_tagged_services,
};
use symfony_dependency_injection::{ContainerBuilder, Error, ErrorKind, Reference, Result};

/// `class AddProcessorsPass implements CompilerPassInterface`.
#[derive(Debug, Clone, Default)]
pub struct AddProcessorsPass;

impl AddProcessorsPass {
    /// `AddProcessorsPass::class`.
    pub const CLASS: &'static str =
        "Symfony\\Bundle\\MonologBundle\\DependencyInjection\\Compiler\\AddProcessorsPass";

    /// `new AddProcessorsPass()`.
    pub const fn new() -> Self {
        Self
    }
}

/// `$tag[$key]`, when the tag has it.
fn attribute<'a>(tag: &'a Value, key: &str) -> Option<&'a Value> {
    tag.as_array().and_then(|t| t.get(&Key::from(key)))
}

/// `!empty($tag[$key])`.
fn filled(tag: &Value, key: &str) -> bool {
    attribute(tag, key).is_some_and(Value::is_truthy)
}

/// `(string) $value`.
fn string(value: &Value) -> String {
    String::from_utf8_lossy(&value.to_php_string().unwrap_or_default()).into_owned()
}

fn invalid_argument(message: String) -> Error {
    Error::new(
        ErrorKind::Other("InvalidArgumentException".to_owned()),
        message,
    )
}

impl CompilerPassInterface for AddProcessorsPass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        if !container.has_definition("monolog.logger") {
            return Ok(());
        }

        let mut indexed_tags = PhpArray::new();
        let mut i: i64 = 1;

        let tagged = container.find_tagged_service_ids("monolog.processor", false)?;
        for (id, tags) in tagged.iter() {
            let mut tags: Vec<Value> = tags.values().cloned().collect();
            if tags.iter().any(Value::is_truthy) {
                tags.retain(Value::is_truthy);
            }

            for tag in &mut tags {
                let mut attributes = tag.as_array().cloned().unwrap_or_default();
                attributes.insert("index", Value::Int(i));
                *tag = Value::Array(attributes);
                indexed_tags.insert(Key::Int(i), tag.clone());
                i += 1;
            }
            let definition = container.get_definition(id)?;
            let mut all = definition.tags();
            all.insert("monolog.processor", Value::Array(PhpArray::list(tags)));
            definition.set_tags(all);
        }

        let tagged_iterator_argument =
            IteratorArgument::tagged("monolog.processor", Some("index"), true, Vec::new(), true);
        // array_reverse is used because ProcessableHandlerTrait::pushProcessor
        // prepends processors to the beginning of the stack
        let sorted = find_and_sort_tagged_services(tagged_iterator_argument, container, &[])?;
        let mut reversed: Vec<(Key, Value)> =
            sorted.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        reversed.reverse();
        for (index, reference) in reversed {
            let tag = indexed_tags.get(&index).cloned().unwrap_or(Value::Null);
            let reference_id = Reference::from_value(&reference)
                .map_or_else(|| string(&reference), |r| r.id().to_owned());

            if filled(&tag, "channel") && filled(&tag, "handler") {
                return Err(invalid_argument(format!(
                    "You cannot specify both the \"handler\" and \"channel\" attributes for the \"monolog.processor\" tag on service \"{reference_id}\"."
                )));
            }

            let definitions = if filled(&tag, "handler") {
                let handler = attribute(&tag, "handler").map_or_else(String::new, string);
                let mut parent_def =
                    container.find_definition(&format!("monolog.handler.{handler}"))?;
                let definitions = vec![parent_def.clone()];
                while parent_def.class().is_none_or(|c| c.is_empty() || c == "0")
                    && parent_def.is_child()
                {
                    let parent = parent_def.parent().unwrap_or_default();
                    parent_def = container.find_definition(&parent)?;
                }
                let class = container
                    .get_parameter_bag()
                    .resolve_value(&parent_def.class().map_or(Value::Null, Value::from), &[])?;
                let registry = container.class_registry();
                let accepts = registry
                    .class(&string(&class))
                    .is_some_and(|c| registry.find_method(&c, "pushProcessor").is_some());
                if !accepts {
                    return Err(invalid_argument(format!(
                        "The \"{handler}\" handler does not accept processors."
                    )));
                }
                definitions
            } else if filled(&tag, "channel") {
                let channel = attribute(&tag, "channel").map_or_else(String::new, string);
                let logger_id = if channel == "app" {
                    "monolog.logger".to_owned()
                } else {
                    format!("monolog.logger.{channel}")
                };
                vec![container.get_definition(&logger_id)?]
            } else {
                let logger_ids =
                    container.find_tagged_service_ids("monolog.channel_logger", false)?;
                if logger_ids.is_empty() {
                    vec![container.get_definition("monolog.logger_prototype")?]
                } else {
                    let mut definitions = Vec::new();
                    for (logger_id, _) in logger_ids.iter() {
                        definitions.push(container.get_definition(logger_id)?);
                    }
                    definitions
                }
            };

            let processor = if filled(&tag, "method") {
                let method = attribute(&tag, "method").cloned().unwrap_or(Value::Null);
                Value::Array(php_array![reference, method])
            } else {
                // If no method is defined, fallback to use __invoke
                reference
            };
            for definition in definitions {
                definition.add_method_call(
                    "pushProcessor",
                    php_array![processor.clone()],
                    false,
                )?;
            }
        }
        Ok(())
    }
}
