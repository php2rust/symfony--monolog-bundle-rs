//! Port of Symfony\Bundle\MonologBundle\DependencyInjection\Configuration:
//! the `monolog` configuration tree.
//!
//! PHP's deprecations and warnings inside the closures (`null` passed to
//! a string function) are not reported; the values PHP goes on with are
//! used.
//!
//! Symfony source copyright (c) Fabien Potencier; distributed under MIT.
//!
//! Upstream: symfony/monolog-bundle src/DependencyInjection/Configuration.php

use monolog::Logger;
use monolog::handler::SyslogUdpHandler;
use php2rs_compatibility_tools::value::numeric::{Number, int_cast, is_numeric, octdec};
use php2rs_compatibility_tools::value::string::trim;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value, php_array};
use symfony_config::definition::builder::{ArrayNodeDefinition, NodeBuilder, TreeBuilder};
use symfony_config::php::{error_type_name, implode, to_bytes};
use symfony_config::{Class, ConfigurationInterface, Error, composer};
use symfony_console::output::output;

use crate::php::{
    empty, get, is, is_loggly_tag, isset, strtolower, strtoupper, version_compare_op,
};

/// `Configuration::class`.
pub const CLASS: &str = "Symfony\\Bundle\\MonologBundle\\DependencyInjection\\Configuration";

/// `\LOG_PID`.
const LOG_PID: i64 = 1;

/// `Level::Error->value`.
const LEVEL_ERROR: i64 = 400;

/// The root node, `monolog`.
type Root = ArrayNodeDefinition<TreeBuilder>;
/// `handlers`.
type Handlers = ArrayNodeDefinition<NodeBuilder<Root>>;
/// A handler: the prototype of `handlers`.
type HandlerNode = ArrayNodeDefinition<Handlers>;

/// `final class Configuration implements ConfigurationInterface`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Configuration;

impl Configuration {
    /// `new Configuration()`.
    pub const fn new() -> Self {
        Self
    }
}

impl ConfigurationInterface for Configuration {
    /// `getConfigTreeBuilder()`.
    fn get_config_tree_builder(&self) -> Result<TreeBuilder, Error> {
        let tree_builder = TreeBuilder::new("monolog")?;
        let root_node = tree_builder.get_root_node();

        let handlers = root_node
            .fix_xml_config("channel", None)
            .fix_xml_config("handler", None)
            .children()
            .scalar_node("use_microseconds")?
            .default_true()?
            .end()
            .string_node("timezone")?
            .info("The timezone used for the timestamp of every log record (e.g. \"UTC\" or \"Europe/Paris\"). Defaults to the PHP default timezone.")
            .default_null()?
            .end()
            .array_node("channels", None)?
            .info("List of additional channels to create. The \"app\" channel is already created by default. Channels are also automatically created for services using the \"monolog.logger\" DI tag with a custom channel attribute.")
            .can_be_unset(true)
            .prototype("scalar")?
            .end()
            .end()
            .array_node("handlers", None)?;

        handlers
            .can_be_unset(true)
            .use_attribute_as_key("name", true)
            .validate()
            .if_true_with(|v| isset(v, "debug"))
            .then_invalid(
                "The \"debug\" name cannot be used as it is reserved for the handler of the profiler",
            )
            .end()?
            .example(php_array![
                "syslog" => php_array![
                    "type" => "stream",
                    "path" => "/var/log/symfony.log",
                    "level" => "ERROR",
                    "bubble" => "false",
                    "formatter" => "my_formatter",
                ],
                "main" => php_array![
                    "type" => "fingers_crossed",
                    "action_level" => "WARNING",
                    "buffer_size" => 30,
                    "handler" => "custom",
                ],
                "custom" => php_array![
                    "type" => "service",
                    "id" => "my_handler",
                ],
            ])?;

        let handler_node = handlers
            .array_prototype()?
            .fix_xml_config("member", None)
            .fix_xml_config("excluded_http_code", None)
            .fix_xml_config("tag", None)
            .fix_xml_config("accepted_level", None)
            .fix_xml_config("header", None)
            .fix_xml_config("parameter", None)
            .can_be_unset(true);

        add_handler_children(&handler_node)?;

        add_gelf_section(&handler_node)?;
        add_mongodb_section(&handler_node)?;
        add_elasticsearch_section(&handler_node)?;
        add_redis_section(&handler_node)?;
        add_predis_section(&handler_node)?;
        add_mailer_section(&handler_node)?;
        add_verbosity_level_section(&handler_node)?;
        add_channels_section(&handler_node)?;

        add_handler_validation(&handler_node)?;

        Ok(tree_builder)
    }
}

/// The handler's own options, in upstream's order.
#[expect(clippy::too_many_lines, reason = "one fluent chain, as upstream's")]
fn add_handler_children(handler_node: &HandlerNode) -> Result<(), Error> {
    handler_node
        .children()
        .scalar_node("type")?
        .is_required()?
        .before_normalization()
        .if_string()
        .then(|v| {
            Ok(match &v {
                Value::String(s) => Value::String(strtolower(s.as_bytes())),
                _ => v,
            })
        })
        .if_null()
        .then(|_| Ok(Value::from("null")))
        .end()?
        .end()
        .scalar_node("id")? // service & rollbar
        .end()
        .boolean_node("enabled")?
        .default_true()?
        .end()
        .scalar_node("priority")?
        .default_value(Value::from(0))?
        .end()
        .scalar_node("level")?
        .default_value(Value::from("DEBUG"))?
        .end()
        .boolean_node("bubble")?
        .default_true()?
        .end()
        .boolean_node("interactive_only")?
        .default_false()?
        .end()
        .scalar_node("app_name")?
        .default_null()?
        .end()
        .boolean_node("include_stacktraces")?
        .default_false()?
        .end()
        .scalar_node("base_path")?
        .default_null()?
        .end()
        .array_node("process_psr_3_messages", None)?
        .add_defaults_if_not_set()
        .before_normalization()
        .if_true_with(|v| v.as_array().is_none())
        .then(|v| Ok(Value::Array(php_array!["enabled" => v])))
        .end()?
        .children()
        .boolean_node("enabled")?
        .default_null()?
        .end()
        .scalar_node("date_format")?
        .end()
        .boolean_node("remove_used_context_fields")?
        .end()
        .end()
        .end()
        .scalar_node("path")? // stream and rotating
        .default_value(Value::from("%kernel.logs_dir%/%kernel.environment%.log"))?
        .end()
        .scalar_node("file_permission")? // stream and rotating
        .default_null()?
        .before_normalization()
        .if_string()
        .then(|v| Ok(file_permission(&v)))
        .end()?
        .end()
        .boolean_node("use_locking")? // stream and rotating
        .default_false()?
        .end()
        .scalar_node("filename_format")? // rotating
        .default_value(Value::from("{filename}-{date}"))?
        .end()
        .scalar_node("date_format")? // rotating
        .default_value(Value::from("Y-m-d"))?
        .end()
        .scalar_node("ident")? // syslog and syslogudp
        .default_value(Value::from("php"))?
        .end()
        .scalar_node("logopts")? // syslog
        .default_value(Value::from(LOG_PID))?
        .end()
        .scalar_node("facility")? // syslog
        .default_value(Value::from("user"))?
        .end()
        .scalar_node("max_files")? // rotating
        .default_value(Value::from(0))?
        .end()
        .scalar_node("action_level")? // fingers_crossed
        .default_value(Value::from("WARNING"))?
        .end()
        .scalar_node("activation_strategy")? // fingers_crossed
        .default_null()?
        .end()
        .boolean_node("stop_buffering")? // fingers_crossed
        .default_true()?
        .end()
        .scalar_node("passthru_level")? // fingers_crossed
        .default_null()?
        .end()
        .array_node("excluded_http_codes", None)? // fingers_crossed
        .info("Only for \"fingers_crossed\" handler type")
        .example(php_array![
            403,
            404,
            php_array![400 => php_array!["^/foo", "^/bar"]]
        ])?
        .can_be_unset(true)
        .before_normalization()
        .always_then(excluded_http_codes)
        .end()?
        .array_prototype()?
        .children()
        .scalar_node("code")?
        .end()
        .array_node("urls", None)?
        .prototype("scalar")?
        .end()
        .end()
        .end()
        .end()
        .end()
        .array_node("accepted_levels", None)? // filter
        .can_be_unset(true)
        .prototype("scalar")?
        .end()
        .end()
        .scalar_node("min_level")? // filter
        .default_value(Value::from("DEBUG"))?
        .end()
        .scalar_node("max_level")? // filter
        .default_value(Value::from("EMERGENCY"))?
        .end()
        .scalar_node("buffer_size")? // fingers_crossed and buffer
        .default_value(Value::from(0))?
        .end()
        .boolean_node("flush_on_overflow")? // buffer
        .default_false()?
        .end()
        .scalar_node("handler")? // fingers_crossed, buffer, filter, deduplication, sampling
        .end()
        .scalar_node("url")? // cube
        .end()
        .scalar_node("exchange")? // amqp
        .end()
        .scalar_node("exchange_name")? // amqp
        .default_value(Value::from("log"))?
        .end()
        .scalar_node("channel")? // slack & slackwebhook & telegram
        .default_null()?
        .end()
        .scalar_node("bot_name")? // slack & slackwebhook
        .default_value(Value::from("Monolog"))?
        .end()
        .scalar_node("use_attachment")? // slack & slackwebhook
        .default_true()?
        .end()
        .scalar_node("use_short_attachment")? // slack & slackwebhook
        .default_false()?
        .end()
        .scalar_node("include_extra")? // slack & slackwebhook
        .default_false()?
        .end()
        .scalar_node("icon_emoji")? // slack & slackwebhook
        .default_null()?
        .end()
        .scalar_node("webhook_url")? // slackwebhook
        .end()
        .array_node("exclude_fields", None)?
        .can_be_unset(true)
        .prototype("scalar")?
        .end()
        .end() // slack & slackwebhook
        .scalar_node("token")? // pushover & loggly & logentries & flowdock & rollbar & slack & insightops & telegram
        .end()
        .scalar_node("region")? // insightops
        .end()
        .scalar_node("source")? // flowdock
        .end()
        .boolean_node("use_ssl")? // logentries & insightops
        .default_true()?
        .end()
        .variable_node("user")? // pushover
        .validate()
        .if_true_with(|v| !matches!(v, Value::String(_) | Value::Array(_)))
        .then_invalid("User must be a string or an array.")
        .end()?
        .end()
        .scalar_node("title")? // pushover
        .default_null()?
        .end()
        .scalar_node("host")? // syslogudp
        .default_null()?
        .end()
        .scalar_node("port")? // syslogudp
        .default_value(Value::from(514))?
        .end()
        .scalar_node("rfc")? // syslogudp
        .default_value(Value::from(SyslogUdpHandler::RFC5424))?
        .end()
        .array_node("config", None)?
        .can_be_unset(true)
        .prototype("scalar")?
        .end()
        .end() // rollbar
        .array_node("members", None)? // group, whatfailuregroup, fallbackgroup
        .can_be_unset(true)
        .perform_no_deep_merging()
        .prototype("scalar")?
        .end()
        .end()
        .scalar_node("connection_string")? // socket_handler
        .end()
        .scalar_node("timeout")? // socket_handler, logentries, pushover & slack
        .end()
        .scalar_node("time")? // deduplication
        .default_value(Value::from(60))?
        .end()
        .scalar_node("deduplication_level")? // deduplication
        .default_value(Value::from(LEVEL_ERROR))?
        .end()
        .scalar_node("store")? // deduplication
        .default_null()?
        .end()
        .scalar_node("connection_timeout")? // socket_handler, logentries, pushover & slack
        .end()
        .boolean_node("persistent")? // socket_handler
        .end()
        .scalar_node("message_type")? // error_log
        .default_value(Value::from(0))?
        .end()
        .boolean_node("expand_newlines")? // error_log
        .default_false()?
        .end()
        .scalar_node("parse_mode")? // telegram
        .default_null()?
        .end()
        .boolean_node("disable_webpage_preview")? // telegram
        .default_null()?
        .end()
        .boolean_node("disable_notification")? // telegram
        .default_null()?
        .end()
        .boolean_node("split_long_messages")? // telegram
        .default_false()?
        .end()
        .boolean_node("delay_between_messages")? // telegram
        .default_false()?
        .end()
        .integer_node("topic")? // telegram
        .default_null()?
        .end()
        .integer_node("factor")? // sampling
        .default_value(Value::from(1))?
        .min(1)?
        .end()
        .array_node("tags", None)? // loggly
        .before_normalization()
        .if_string()
        .then(|v| Ok(Value::Array(explode_commas(&v))))
        .end()?
        .before_normalization()
        .if_array()
        .then(|v| trim_and_filter(&v))
        .end()?
        .prototype("scalar")?
        .end()
        .end()
        // console
        .variable_node("console_formatter_options")?
        .default_value(Value::Array(PhpArray::new()))?
        .validate()
        .if_true_with(|v| v.as_array().is_none())
        .then_invalid("The console_formatter_options must be an array.")
        .end()?
        .end()
        .scalar_node("formatter")?
        .end()
        .boolean_node("nested")?
        .default_false()?
        .end()
        .end();
    Ok(())
}

/// `file_permission`'s string normalization: `octdec($v)` for a string
/// that starts with `0`, `(int) $v` otherwise.
fn file_permission(v: &Value) -> Value {
    let Value::String(s) = v else {
        return v.clone();
    };
    if s.as_bytes().starts_with(b"0") {
        match octdec(s.as_bytes()) {
            Number::Int(i) => Value::Int(i),
            Number::Float(f) => Value::Float(f),
        }
    } else {
        Value::Int(int_cast(v))
    }
}

/// `excluded_http_codes`' normalization: `false` stays, every other value
/// goes through `array_map()` into `['code' => ..., 'urls' => [...]]`.
fn excluded_http_codes(values: Value) -> Result<Value, Error> {
    if matches!(values, Value::Bool(false)) {
        return Ok(values);
    }
    let Value::Array(values) = values else {
        return Err(Error::new(
            Class::TypeError,
            format!(
                "array_map(): Argument #2 ($array) must be of type array, {} given",
                error_type_name(&values)
            ),
        ));
    };
    let mut mapped = PhpArray::new();
    for (key, value) in values.iter() {
        let value = match value {
            Value::Array(a) => {
                if isset(value, "code") {
                    value.clone()
                } else {
                    // key($value), current($value)
                    let (code, urls) = a
                        .iter()
                        .next()
                        .map_or((Value::Null, Value::Bool(false)), |(k, v)| {
                            (k.to_value(), v.clone())
                        });
                    Value::Array(php_array!["code" => code, "urls" => urls])
                }
            }
            other => Value::Array(php_array!["code" => other.clone(), "urls" => PhpArray::new()]),
        };
        mapped.insert(key.clone(), value);
    }
    Ok(Value::Array(mapped))
}

/// `explode(',', $v)`.
fn explode_commas(v: &Value) -> PhpArray {
    let Value::String(s) = v else {
        return PhpArray::new();
    };
    PhpArray::list(
        s.as_bytes()
            .split(|&c| c == b',')
            .map(|part| Value::String(PhpString::from(part))),
    )
}

/// `array_filter(array_map('trim', $v))`: keys kept, falsy strings
/// dropped.
fn trim_and_filter(v: &Value) -> Result<Value, Error> {
    let Value::Array(array) = v else {
        return Ok(v.clone());
    };
    let mut filtered = PhpArray::new();
    for (key, value) in array.iter() {
        if let Value::Array(_) | Value::Object(_) = value {
            return Err(Error::new(
                Class::TypeError,
                format!(
                    "trim(): Argument #1 ($string) must be of type string, {} given",
                    error_type_name(value)
                ),
            ));
        }
        let trimmed = Value::String(PhpString::from(trim(&to_bytes(value))));
        if trimmed.is_truthy() {
            filtered.insert(key.clone(), trimmed);
        }
    }
    Ok(Value::Array(filtered))
}

/// `\in_array($v['type'], [...], true)`.
fn type_in(v: &Value, types: &[&str]) -> bool {
    types.iter().any(|t| is(v, "type", t))
}

/// The handler's validation rules, in upstream's order.
#[expect(clippy::too_many_lines, reason = "one fluent chain, as upstream's")]
fn add_handler_validation(handler_node: &HandlerNode) -> Result<(), Error> {
    handler_node
        .validate()
        .if_true_with(|v| is(v, "type", "service") && !empty(v, "formatter"))
        .then_invalid("Service handlers can not have a formatter configured in the bundle, you must reconfigure the service itself instead")
        .end()?
        .validate()
        .if_true_with(|v| {
            type_in(v, &["fingers_crossed", "buffer", "filter", "deduplication", "sampling"])
                && empty(v, "handler")
        })
        .then_invalid("The handler has to be specified to use a FingersCrossedHandler, BufferHandler, FilterHandler, DeduplicationHandler or SamplingHandler")
        .end()?
        .validate()
        .if_true_with(|v| {
            is(v, "type", "fingers_crossed")
                && !empty(v, "excluded_http_codes")
                && !empty(v, "activation_strategy")
        })
        .then_invalid("You can not use excluded_http_codes together with a custom activation_strategy in a FingersCrossedHandler")
        .end()?
        .validate()
        .if_true_with(|v| !is(v, "type", "fingers_crossed") && !empty(v, "excluded_http_codes"))
        .then_invalid("You can only use excluded_http_codes with a FingersCrossedHandler definition")
        .end()?
        .validate()
        .if_true_with(|v| {
            is(v, "type", "filter") && !is(v, "min_level", "DEBUG") && !empty(v, "accepted_levels")
        })
        .then_invalid("You can not use min_level together with accepted_levels in a FilterHandler")
        .end()?
        .validate()
        .if_true_with(|v| {
            is(v, "type", "filter")
                && !is(v, "max_level", "EMERGENCY")
                && !empty(v, "accepted_levels")
        })
        .then_invalid("You can not use max_level together with accepted_levels in a FilterHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "rollbar") && !empty(v, "id") && !empty(v, "token"))
        .then_invalid("You can not use both an id and a token in a RollbarHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "rollbar") && empty(v, "id") && empty(v, "token"))
        .then_invalid("The id or the token has to be specified to use a RollbarHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "telegram") && (empty(v, "token") || empty(v, "channel")))
        .then_invalid("The token and channel have to be specified to use a TelegramBotHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "service") && !isset(v, "id"))
        .then_invalid("The id has to be specified to use a service as handler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "syslogudp") && !isset(v, "host"))
        .then_invalid("The host has to be specified to use a syslogudp as handler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "socket") && !isset(v, "connection_string"))
        .then_invalid("The connection_string has to be specified to use a SocketHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "pushover") && (empty(v, "token") || empty(v, "user")))
        .then_invalid("The token and user have to be specified to use a PushoverHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "slack") && (empty(v, "token") || empty(v, "channel")))
        .then_invalid("The token and channel have to be specified to use a SlackHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "slackwebhook") && empty(v, "webhook_url"))
        .then_invalid("The webhook_url have to be specified to use a SlackWebhookHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "cube") && empty(v, "url"))
        .then_invalid("The url has to be specified to use a CubeHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "amqp") && empty(v, "exchange"))
        .then_invalid("The exchange has to be specified to use a AmqpHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "loggly") && empty(v, "token"))
        .then_invalid("The token has to be specified to use a LogglyHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "loggly") && !empty(v, "tags"))
        .then(check_loggly_tags)
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "logentries") && empty(v, "token"))
        .then_invalid("The token has to be specified to use a LogEntriesHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "insightops") && empty(v, "token"))
        .then_invalid("The token has to be specified to use a InsightOpsHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "flowdock") && empty(v, "token"))
        .then_invalid("The token has to be specified to use a FlowdockHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "flowdock") && empty(v, "from_email"))
        .then_invalid("The from_email has to be specified to use a FlowdockHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "flowdock") && empty(v, "source"))
        .then_invalid("The source has to be specified to use a FlowdockHandler")
        .end()?
        .validate()
        .if_true_with(|v| is(v, "type", "server_log") && empty(v, "host"))
        .then_invalid("The host has to be specified to use a ServerLogHandler")
        .end()?
        .validate()
        .if_true_with(interactive_only_needs_bridge_7_4)
        .then_invalid("The interactive_only flag requires symfony/monolog-bridge 7.4 or higher")
        .end()?;
    Ok(())
}

/// `preg_grep('/^[a-z0-9][a-z0-9\.\-_]*$/i', $v['tags'], PREG_GREP_INVERT)`
/// must be empty.
fn check_loggly_tags(v: Value) -> Result<Value, Error> {
    let invalid: Vec<Vec<u8>> =
        get(&v, "tags")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |tags| {
                tags.values()
                    .map(to_bytes)
                    .filter(|tag| !is_loggly_tag(tag))
                    .collect()
            });
    if !invalid.is_empty() {
        let mut message = b"The following Loggly tags are invalid: \"".to_vec();
        message.extend(implode(b"\", \"", invalid));
        message.extend_from_slice(b"\".");
        return Err(Error::new(Class::InvalidConfiguration, message));
    }
    Ok(v)
}

/// `$v['interactive_only'] && version_compare(InstalledVersions::getVersion(
/// 'symfony/monolog-bridge'), '7.4.0', '<')`.
fn interactive_only_needs_bridge_7_4(v: &Value) -> Result<bool, Error> {
    if !get(v, "interactive_only").is_some_and(Value::is_truthy) {
        return Ok(false);
    }
    let version = composer::get_version("symfony/monolog-bridge")?.unwrap_or_default();
    Ok(version_compare_op(version.as_bytes(), b"7.4.0", "<").unwrap_or(false))
}

fn add_gelf_section(handler_node: &HandlerNode) -> Result<(), Error> {
    handler_node
        .children()
        .array_node("publisher", None)?
        .can_be_unset(true)
        .before_normalization()
        .if_string()
        .then(|v| Ok(Value::Array(php_array!["id" => v])))
        .end()?
        .children()
        .scalar_node("id")?
        .end()
        .scalar_node("hostname")?
        .end()
        .scalar_node("port")?
        .default_value(Value::from(12201))?
        .end()
        .scalar_node("chunk_size")?
        .default_value(Value::from(1420))?
        .end()
        .enum_node("encoder")?
        .values(vec![Value::from("json"), Value::from("compressed_json")])?
        .end()
        .end()
        .validate()
        .if_true_with(|v| !isset(v, "id") && !isset(v, "hostname"))
        .then_invalid("What must be set is either the hostname or the id.")
        .end()?
        .end()
        .end()
        .validate()
        .if_true_with(|v| is(v, "type", "gelf") && !isset(v, "publisher"))
        .then_invalid("The publisher has to be specified to use a GelfHandler")
        .end()?;
    Ok(())
}

fn add_mongodb_section(handler_node: &HandlerNode) -> Result<(), Error> {
    handler_node
        .children()
        .array_node("mongodb", None)?
        .can_be_unset(true)
        .before_normalization()
        .if_string()
        .then(|v| Ok(Value::Array(php_array!["id" => v])))
        .end()?
        .children()
        .scalar_node("id")?
        .info("ID of a MongoDB\\Client service")
        .example("doctrine_mongodb.odm.logs_connection")?
        .end()
        .scalar_node("uri")?
        .end()
        .scalar_node("username")?
        .end()
        .scalar_node("password")?
        .end()
        .scalar_node("database")?
        .default_value(Value::from("monolog"))?
        .end()
        .scalar_node("collection")?
        .default_value(Value::from("logs"))?
        .end()
        .end()
        .validate()
        .if_true_with(|v| !isset(v, "id") && !isset(v, "uri"))
        .then_invalid(
            "The \"mongodb\" handler configuration requires either a service \"id\" or a connection \"uri\".",
        )
        .end()?
        .end()
        .end()
        .validate()
        .if_true_with(|v| is(v, "type", "mongodb") && !isset(v, "mongodb"))
        .then_invalid(
            "The \"mongodb\" configuration has to be specified to use a \"mongodb\" handler type.",
        )
        .end()?;
    Ok(())
}

fn add_elasticsearch_section(handler_node: &HandlerNode) -> Result<(), Error> {
    handler_node
        .children()
        .array_node("elasticsearch", None)?
        .can_be_unset(true)
        .before_normalization()
        .if_string()
        .then(|v| Ok(Value::Array(php_array!["id" => v])))
        .end()?
        .children()
        .scalar_node("id")?
        .end()
        .array_node("hosts", None)?
        .prototype("scalar")?
        .end()
        .end()
        .scalar_node("host")?
        .end()
        .scalar_node("port")?
        .default_value(Value::from(9200))?
        .end()
        .scalar_node("transport")?
        .default_value(Value::from("Http"))?
        .end()
        .scalar_node("user")?
        .default_null()?
        .end()
        .scalar_node("password")?
        .default_null()?
        .end()
        .end()
        .validate()
        .if_true_with(|v| !isset(v, "id") && !isset(v, "host") && !isset(v, "hosts"))
        .then_invalid("What must be set is either the host or the id.")
        .end()?
        .end()
        .scalar_node("index")? // elastic_search & elastica
        .default_value(Value::from("monolog"))?
        .end()
        .scalar_node("document_type")? // elastic_search & elastica
        .default_value(Value::from("logs"))?
        .end()
        .scalar_node("ignore_error")? // elastic_search & elastica
        .default_value(Value::from(false))?
        .end()
        .end();
    Ok(())
}

fn add_redis_section(handler_node: &HandlerNode) -> Result<(), Error> {
    handler_node
        .children()
        .array_node("redis", None)?
        .can_be_unset(true)
        .before_normalization()
        .if_string()
        .then(|v| Ok(Value::Array(php_array!["id" => v])))
        .end()?
        .children()
        .scalar_node("id")?
        .end()
        .scalar_node("host")?
        .end()
        .scalar_node("password")?
        .default_null()?
        .end()
        .scalar_node("port")?
        .default_value(Value::from(6379))?
        .end()
        .scalar_node("database")?
        .default_value(Value::from(0))?
        .end()
        .scalar_node("key_name")?
        .default_value(Value::from("monolog_redis"))?
        .end()
        .end()
        .validate()
        .if_true_with(|v| !isset(v, "id") && !isset(v, "host"))
        .then_invalid("What must be set is either the host or the service id of the Redis client.")
        .end()?
        .end()
        .end()
        .validate()
        .if_true_with(|v| is(v, "type", "redis") && empty(v, "redis"))
        .then_invalid("The host has to be specified to use a RedisLogHandler")
        .end()?;
    Ok(())
}

fn add_predis_section(handler_node: &HandlerNode) -> Result<(), Error> {
    handler_node
        .children()
        .array_node("predis", None)?
        .set_deprecated(
            "symfony/monolog-bundle",
            "4.1",
            "The \"%node%\" option is deprecated and ignored, use the \"redis\" option to configure the Predis client.",
        )
        .can_be_unset(true)
        .before_normalization()
        .if_string()
        .then(|v| Ok(Value::Array(php_array!["id" => v])))
        .end()?
        .children()
        .scalar_node("id")?
        .end()
        .scalar_node("host")?
        .end()
        .end()
        .validate()
        .if_true_with(|v| !isset(v, "id") && !isset(v, "host"))
        .then_invalid("What must be set is either the host or the service id of the Predis client.")
        .end()?
        .end()
        .end()
        .validate()
        .if_true_with(|v| is(v, "type", "predis") && empty(v, "redis"))
        .then_invalid("The host has to be specified to use a RedisLogHandler")
        .end()?;
    Ok(())
}

fn add_mailer_section(handler_node: &HandlerNode) -> Result<(), Error> {
    handler_node
        .children()
        .scalar_node("from_email")? // native_mailer, symfony_mailer and flowdock
        .end()
        .array_node("to_email", None)? // native_mailer and symfony_mailer
        .prototype("scalar")?
        .end()
        .before_normalization()
        .if_string()
        .then(|v| Ok(Value::Array(PhpArray::list([v]))))
        .end()?
        .end()
        .scalar_node("subject")? // native_mailer and symfony_mailer
        .end()
        .scalar_node("content_type")? // symfony_mailer
        .default_null()?
        .end()
        .array_node("headers", None)? // native_mailer
        .can_be_unset(true)
        .scalar_prototype()?
        .end()
        .end()
        .array_node("parameters", None)? // native_mailer
        .can_be_unset(true)
        .scalar_prototype()?
        .validate()
        .if_true_with(|v| to_bytes(v).iter().any(|c| matches!(c, b'\r' | b'\n')))
        .then_invalid("Mailer parameters can not contain newline characters for security reasons.")
        .end()?
        .end()
        .end()
        .scalar_node("mailer")? // symfony_mailer
        .default_null()?
        .end()
        .array_node("email_prototype", None)? // symfony_mailer
        .can_be_unset(true)
        .before_normalization()
        .if_string()
        .then(|v| Ok(Value::Array(php_array!["id" => v])))
        .end()?
        .children()
        .scalar_node("id")?
        .is_required()?
        .end()
        .scalar_node("method")?
        .default_null()?
        .end()
        .end()
        .end()
        .end()
        .validate()
        .if_true_with(|v| {
            is(v, "type", "native_mailer")
                && (empty(v, "from_email") || empty(v, "to_email") || empty(v, "subject"))
        })
        .then_invalid(
            "The sender, recipient and subject have to be specified to use a NativeMailerHandler",
        )
        .end()?
        .validate()
        .if_true_with(|v| {
            is(v, "type", "symfony_mailer")
                && empty(v, "email_prototype")
                && (empty(v, "from_email") || empty(v, "to_email") || empty(v, "subject"))
        })
        .then_invalid("The sender, recipient and subject or an email prototype have to be specified to use the Symfony MailerHandler")
        .end()?;
    Ok(())
}

/// `OutputInterface::VERBOSITY_*` by constant name, for `\defined()` and
/// `\constant()`.
const fn verbosity_constant(name: &[u8]) -> Option<i64> {
    Some(match name {
        b"VERBOSITY_SILENT" => output::VERBOSITY_SILENT,
        b"VERBOSITY_QUIET" => output::VERBOSITY_QUIET,
        b"VERBOSITY_NORMAL" => output::VERBOSITY_NORMAL,
        b"VERBOSITY_VERBOSE" => output::VERBOSITY_VERBOSE,
        b"VERBOSITY_VERY_VERBOSE" => output::VERBOSITY_VERY_VERBOSE,
        b"VERBOSITY_DEBUG" => output::VERBOSITY_DEBUG,
        _ => return None,
    })
}

/// `verbosity_levels`' normalization: numeric indexes 0 to 4 and the
/// verbosity constants give the constants' names, other keys are
/// upper-cased.
fn verbosity_names(v: Value) -> Value {
    let Value::Array(levels) = &v else {
        return v;
    };
    let verbosities: [(i64, &str); 10] = [
        (0, "VERBOSITY_QUIET"),
        (1, "VERBOSITY_NORMAL"),
        (2, "VERBOSITY_VERBOSE"),
        (3, "VERBOSITY_VERY_VERBOSE"),
        (4, "VERBOSITY_DEBUG"),
        (output::VERBOSITY_QUIET, "VERBOSITY_QUIET"),
        (output::VERBOSITY_NORMAL, "VERBOSITY_NORMAL"),
        (output::VERBOSITY_VERBOSE, "VERBOSITY_VERBOSE"),
        (output::VERBOSITY_VERY_VERBOSE, "VERBOSITY_VERY_VERBOSE"),
        (output::VERBOSITY_DEBUG, "VERBOSITY_DEBUG"),
    ];
    let mut map = PhpArray::new();
    for (verbosity, level) in levels.iter() {
        let name = match verbosity {
            Key::Int(i) => verbosities
                .iter()
                .find(|(n, _)| n == i)
                .map_or_else(|| Key::from(i.to_string()), |(_, name)| Key::from(*name)),
            Key::Str(s) => Key::from(strtoupper(s.as_bytes())),
        };
        map.insert(name, level.clone());
    }
    Value::Array(map)
}

/// `Logger::toMonologLevel($level)->value`, with PHP's coercion of the
/// argument to `Level|string|int`: `None` for an undefined level (the
/// `Psr\Log\InvalidArgumentException` upstream catches).
fn monolog_level(level: &Value) -> Result<Option<i64>, Error> {
    let result = match level {
        Value::Int(i) => Logger::to_monolog_level(*i),
        Value::Bool(b) => Logger::to_monolog_level(i64::from(*b)),
        #[expect(
            clippy::cast_possible_truncation,
            reason = "an integral float within i64, as PHP's coercion to int"
        )]
        Value::Float(f) if f.fract() == 0.0 && f.abs() < 9.2e18 => {
            Logger::to_monolog_level(*f as i64)
        }
        Value::String(_) | Value::Float(_) => {
            Logger::to_monolog_level(String::from_utf8_lossy(&to_bytes(level)).as_ref())
        }
        other => {
            return Err(Error::new(
                Class::TypeError,
                format!(
                    "Monolog\\Logger::toMonologLevel(): Argument #1 ($level) must be of type Monolog\\Level|string|int, {} given",
                    error_type_name(other)
                ),
            ));
        }
    };
    Ok(result.ok().map(monolog::Level::value))
}

/// `verbosity_levels`' validation: a map from verbosity constant to level
/// value.
fn verbosity_map(v: Value) -> Result<Value, Error> {
    let Value::Array(levels) = &v else {
        return Ok(v);
    };
    let mut map = PhpArray::new();
    for (verbosity, level) in levels.iter() {
        let name = verbosity.bytes();
        let Some(constant) = verbosity_constant(&name) else {
            let mut message = b"The configured verbosity \"".to_vec();
            message.extend_from_slice(&name);
            message.extend_from_slice(b"\" is invalid as it is not defined in Symfony\\Component\\Console\\Output\\OutputInterface.");
            return Err(Error::new(Class::InvalidConfiguration, message));
        };
        let Some(value) = monolog_level(level)? else {
            let mut message = b"The configured minimum log level \"".to_vec();
            message.extend(to_bytes(level));
            message.extend_from_slice(b"\" for verbosity \"");
            message.extend_from_slice(&name);
            message.extend_from_slice(b"\" is invalid as it is not defined in Monolog\\Logger.");
            return Err(Error::new(Class::InvalidConfiguration, message));
        };
        map.insert(Key::Int(constant), Value::Int(value));
    }
    Ok(Value::Array(map))
}

fn add_verbosity_level_section(handler_node: &HandlerNode) -> Result<(), Error> {
    handler_node
        .children()
        .array_node("verbosity_levels", None)? // console
        .before_normalization()
        .if_array()
        .then(|v| Ok(verbosity_names(v)))
        .end()?
        .children()
        .scalar_node("VERBOSITY_QUIET")?
        .default_value(Value::from("ERROR"))?
        .end()
        .scalar_node("VERBOSITY_NORMAL")?
        .default_value(Value::from("WARNING"))?
        .end()
        .scalar_node("VERBOSITY_VERBOSE")?
        .default_value(Value::from("NOTICE"))?
        .end()
        .scalar_node("VERBOSITY_VERY_VERBOSE")?
        .default_value(Value::from("INFO"))?
        .end()
        .scalar_node("VERBOSITY_DEBUG")?
        .default_value(Value::from("DEBUG"))?
        .end()
        .end()
        .validate()
        .always_then(verbosity_map)
        .end()?
        .end()
        .end();
    Ok(())
}

/// `\is_array($v) && is_numeric(key($v))`.
fn first_key_is_numeric(v: &Value) -> bool {
    v.as_array()
        .and_then(|a| a.keys().next())
        .is_some_and(|k| match k {
            Key::Int(_) => true,
            Key::Str(s) => is_numeric(s.as_bytes()),
        })
}

/// `channels`' validation: the elements, with `!` marking exclusion, all
/// inclusive or all exclusive, de-duplicated; `null` for none.
#[expect(
    clippy::needless_pass_by_value,
    reason = "an ExprBuilder closure takes the value"
)]
fn channels(v: Value) -> Result<Value, Error> {
    let mut is_exclusive = match get(&v, "type") {
        Some(t) if !t.is_null() => {
            Some(matches!(t, Value::String(s) if s.as_bytes() == b"exclusive"))
        }
        _ => None,
    };

    let mut elements: Vec<Value> = Vec::new();
    if let Some(Value::Array(list)) = get(&v, "elements") {
        for element in list.values() {
            let bytes = to_bytes(element);
            if let Some(rest) = bytes.strip_prefix(b"!") {
                if is_exclusive == Some(false) {
                    return Err(Error::new(
                        Class::InvalidConfiguration,
                        "Cannot combine exclusive/inclusive definitions in channels list.",
                    ));
                }
                elements.push(Value::String(PhpString::from(rest)));
                is_exclusive = Some(true);
            } else {
                if is_exclusive == Some(true) {
                    return Err(Error::new(
                        Class::InvalidConfiguration,
                        "Cannot combine exclusive/inclusive definitions in channels list.",
                    ));
                }
                elements.push(element.clone());
                is_exclusive = Some(false);
            }
        }
    }

    if elements.is_empty() {
        return Ok(Value::Null);
    }

    // array_unique($elements): the first of each string value, keys kept.
    let mut unique = PhpArray::new();
    let mut seen: Vec<Vec<u8>> = Vec::new();
    for (i, element) in (0_i64..).zip(elements) {
        let bytes = to_bytes(&element);
        if !seen.contains(&bytes) {
            seen.push(bytes);
            unique.insert(Key::Int(i), element);
        }
    }

    Ok(Value::Array(php_array![
        "type" => if is_exclusive == Some(true) { "exclusive" } else { "inclusive" },
        "elements" => unique,
    ]))
}

fn add_channels_section(handler_node: &HandlerNode) -> Result<(), Error> {
    handler_node
        .children()
        .array_node("channels", None)?
        .fix_xml_config("channel", Some(b"elements"))
        .can_be_unset(true)
        .before_normalization()
        .if_string()
        .then(|v| Ok(Value::Array(php_array!["elements" => PhpArray::list([v])])))
        .end()?
        .before_normalization()
        .if_true_with(first_key_is_numeric)
        .then(|v| Ok(Value::Array(php_array!["elements" => v])))
        .end()?
        .validate()
        .if_true_with(|v| !v.is_truthy())
        .then_unset()
        .end()?
        .validate()
        .always_then(channels)
        .end()?
        .children()
        .scalar_node("type")?
        .validate()
        .if_not_in_array(vec![Value::from("inclusive"), Value::from("exclusive")])
        .then_invalid("The type of channels has to be inclusive or exclusive")
        .end()?
        .end()
        .array_node("elements", None)?
        .prototype("scalar")?
        .end()
        .end()
        .end()
        .end()
        .end();
    Ok(())
}
