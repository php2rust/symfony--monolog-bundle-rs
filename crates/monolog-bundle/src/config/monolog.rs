//! Port of config/monolog.php: the bundle's base services (the `logger`
//! aliases, the `app` channel logger and its prototype, the formatters,
//! the HTTP client and the handler lifecycle manager).
//!
//! Symfony source copyright (c) Fabien Potencier; distributed under MIT.
//!
//! Upstream: symfony/monolog-bundle config/monolog.php

use php2rs_compatibility_tools::value::{PhpArray, php_array};
use symfony_dependency_injection::Result;
use symfony_dependency_injection::loader::configurator::{
    ContainerConfigurator, abstract_arg, param,
};

/// `return static function (ContainerConfigurator $container) { ... }`.
pub(super) fn configure(container: &ContainerConfigurator) -> Result<()> {
    let services = container.services()?;

    services.alias("logger", "monolog.logger")?;
    services.alias("Psr\\Log\\LoggerInterface", "logger")?;

    services
        .set(Some("monolog.logger"), None)?
        .parent("monolog.logger_prototype")?
        .args(php_array!["index_0" => "app"])?
        .call(
            "useMicrosecondTimestamps",
            php_array![param("monolog.use_microseconds")],
            false,
        )?
        .tag("monolog.channel_logger", PhpArray::new())?;

    services
        .set(Some("monolog.logger_prototype"), Some("Monolog\\Logger"))?
        .args(php_array![abstract_arg("channel")])?
        .r#abstract(true)?;

    // Formatters
    for (id, class) in [
        (
            "monolog.formatter.chrome_php",
            "Monolog\\Formatter\\ChromePHPFormatter",
        ),
        (
            "monolog.formatter.gelf_message",
            "Monolog\\Formatter\\GelfMessageFormatter",
        ),
        (
            "monolog.formatter.google",
            "Monolog\\Formatter\\GoogleCloudLoggingFormatter",
        ),
        (
            "monolog.formatter.html",
            "Monolog\\Formatter\\HtmlFormatter",
        ),
        (
            "monolog.formatter.json",
            "Monolog\\Formatter\\JsonFormatter",
        ),
        (
            "monolog.formatter.line",
            "Monolog\\Formatter\\LineFormatter",
        ),
        (
            "monolog.formatter.syslog",
            "Monolog\\Formatter\\SyslogFormatter",
        ),
        (
            "monolog.formatter.loggly",
            "Monolog\\Formatter\\LogglyFormatter",
        ),
        (
            "monolog.formatter.normalizer",
            "Monolog\\Formatter\\NormalizerFormatter",
        ),
        (
            "monolog.formatter.scalar",
            "Monolog\\Formatter\\ScalarFormatter",
        ),
        (
            "monolog.formatter.wildfire",
            "Monolog\\Formatter\\WildfireFormatter",
        ),
    ] {
        services.set(Some(id), Some(class))?;
    }

    services
        .set(
            Some("monolog.formatter.logstash"),
            Some("Monolog\\Formatter\\LogstashFormatter"),
        )?
        .args(php_array!["app"])?;

    services
        .set(
            Some("monolog.http_client"),
            Some("Symfony\\Contracts\\HttpClient\\HttpClientInterface"),
        )?
        .factory(php_array![
            "Symfony\\Component\\HttpClient\\HttpClient",
            "create"
        ])?;

    services
        .set(
            Some("monolog.handler_lifecycle_manager"),
            Some("Symfony\\Bundle\\MonologBundle\\HandlerLifecycleManager"),
        )?
        .public()?
        .args(php_array![abstract_arg(
            "Iterator of handler services, populated by AddHandlersToManagerPass"
        )])?;

    Ok(())
}
