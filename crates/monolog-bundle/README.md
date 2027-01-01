<a href="https://php2rust.io"><img src="https://raw.githubusercontent.com/php2rust/.github/main/php2rust.svg" alt="php2rust — PHP to Rust" width="360" height="88"></a>

[Website](https://php2rust.io) · [All projects](https://github.com/php2rust)

_php2rust is an independent project. It is not affiliated with, or endorsed by, the authors of the original PHP software._

# Symfony MonologBundle

The crate `php2rs-rustfony-monolog-bundle`: a port of `symfony/monolog-bundle` v4.1.0 (`a22de65d`), as installed by
symfony/demo. MIT; Symfony source and tests copyright Fabien Potencier.
Unofficial, not affiliated with or endorsed by Symfony or PHP.

Each PHP file ported adds a row here; nothing outside this table is
claimed. The bundle wires Monolog's classes into the container by name;
the configuration tree asks the monolog port (php2rust/Seldaek--monolog-rs)
for level names, and symfony/console's port for the verbosity constants.
PHP's deprecations and warnings inside the tree's closures (`octdec()`'s
invalid characters, `null` given to a string function) are not reported;
the code goes on as PHP does after them.

The recorded vectors come from PHP 8.4.27 on a Composer install of
`oracle/composer.json` (`scripts/record.sh configuration`,
`tests/data/configuration.json`; `scripts/record.sh services`,
`tests/data/services.json`; `scripts/record.sh extension`,
`tests/data/extension.json`). The extension tests run on the class
metadata that recorder takes from PHP's reflection: an install without the
optional packages (gelf, mongodb, elastica, predis, the Redis extension,
symfony/http-client-contracts), so those branches throw upstream's
messages there; `testMongoDB` adds `MongoDB\Client` to the registry.
`register_classes()` gives a registry the bundle's `Configuration`
and the constructors of Monolog's classes.
`scripts/record.sh run_time` (`tests/data/run_time.json`) records what the
handlers of a compiled container write, and `scripts/record.sh bridge`
(`tests/data/bridge.json`) what the console and the files get from the
classes of symfony/monolog-bridge.

The service file `config/monolog.php` is embedded under
`vendor://symfony/monolog-bundle/config` with its Rust port, which the
`PhpFileLoader` that loads it runs (`config::php_files()`).

| Contract | Source | Evidence |
|---|---|---|
| `config/monolog.php` loaded into an empty container leaves upstream's definitions (class, parent, flags, factory, arguments with the named `index_0`, method calls, tags), aliases and parameters, in upstream's order | `config/monolog.php` | 1 recorded container |
| `LoggerChannelPass`: a channel logger (a child of `monolog.logger_prototype`, tagged `monolog.channel_logger`) and a `LoggerInterface $<channel>Logger` alias per tagged channel and additional channel; `logger` references in arguments and method calls replaced, the logger bound (to one argument with `argument`), the binding marked used; handlers pushed on their channels (inclusive, exclusive, all), with upstream's message for an unknown channel | `src/DependencyInjection/Compiler/LoggerChannelPass.php` | LoggerChannelPassTest (12 of 12) |
| `AddProcessorsPass`: `pushProcessor` calls by priority (reversed), on the handler (when its class, through parents, has `pushProcessor()`), the channel's logger, every channel logger or the prototype; empty tags dropped when others exist; `[service, method]` processors; upstream's messages | `src/DependencyInjection/Compiler/AddProcessorsPass.php` | AddProcessorsPassTest (3 of 3) |
| `AddHandlersToManagerPass`: the lifecycle manager's argument, an iterator of the `monolog.handler` services as references that ignore uninitialized services | `src/DependencyInjection/Compiler/AddHandlersToManagerPass.php` | MonologExtensionTest::testHandlerLifecycleManagerReceivesWeakReferencesToAllHandlers |
| The `monolog` tree: `use_microseconds`, `timezone`, `channels` and every handler option with upstream's defaults, normalizations (type, `file_permission`, `excluded_http_codes`, `process_psr_3_messages`, Loggly `tags`, `to_email`, the `publisher`/`mongodb`/`elasticsearch`/`redis`/`predis`/`email_prototype` service shorthands, `verbosity_levels`, inclusive/exclusive `channels`), XML plural names, validation rules and messages, the deprecated `predis` option; `YamlReferenceDumper`'s and `XmlReferenceDumper`'s reference of it; `version_compare()` for the `interactive_only` check | `src/DependencyInjection/Configuration.php` | ConfigurationTest (19 of 19); 119 recorded cases, both reference dumps, 672 recorded `version_compare()` results |
| `MonologExtension`: loads `config/monolog.php`, sets `monolog.use_microseconds`, the prototype's timezone, `monolog.handlers_to_channels` (by priority, then last declared first, nested handlers left out) and `monolog.additional_channels`; one definition per enabled handler for each of the 42 types (class, arguments, method calls, inline client/transport/formatter definitions, `sha1()`-named notifier, formatter and dedup store, `ContainerBuilder::hash()`-named PSR-3 processors, `FormatterConfigurator` configurator, `kernel.reset` on resettable top-level handlers, `monolog.handler` on all), service aliases, disabled group members skipped; autoconfiguration of processors, resettables and `TokenProcessor`, and the `AsMonologProcessor` and `WithMonologChannel` attributes; upstream's messages | `src/DependencyInjection/MonologExtension.php` | MonologExtensionTest (36 of 36), YamlMonologExtensionTest (16 of 16; the XML variant is skipped upstream on Symfony 8.1); 103 recorded containers or exceptions |
| Monolog's classes as services (`services`): `Logger`, 15 handlers, 2 activation strategies, 6 formatters and 8 processors with their constructors and the methods that the definitions call, so a compiled container makes its loggers and they write the same files; the classes that need a client of another package are not here, an application gives them with `services::handler_value()` and the related functions | `monolog/monolog` | 24 recorded containers with their log files |
| The classes of symfony/monolog-bridge as services (`services`): `ConsoleHandler` (a subscriber of the events of the console in the container's event dispatcher; `$output` is always `null`), `ConsoleFormatter`, `ServerLogHandler` and `HttpCodeActivationStrategy` (`excluded_http_codes`), with the constructors that the definitions call; `ChromePhpHandler`, `FirePHPHandler`, `MailerHandler` and the processors of the bridge are not here | symfony/monolog-bridge 8.2.2 | 17 recorded containers (`scripts/record.sh bridge`, `tests/data/bridge.json`); `ServerLogHandler` only in the tests of the bridge |
| `FormatterConfigurator`: on a `HandlerInterface`, `includeStacktraces()` on a `LineFormatter` or `JsonFormatter` and `setBasePath()` on a `LineFormatter` only, nothing when neither option is set; PHP's `TypeError` for another value | `src/DependencyInjection/FormatterConfigurator.php` | FormatterConfiguratorTest (6 of 6), over monolog-rs formatters |
| `HandlerLifecycleManager`: `close()` calls `close()` on each handler of its iterable (an array, the container's `RewindableGenerator` or an `IteratorAggregate`), so only handlers the container already made | `src/HandlerLifecycleManager.php` | monolog_bundle_test (no upstream test) |
| `MonologBundle`: `build()` adds the three passes before optimization; `shutdown()` closes the lifecycle manager's handlers when the container has it; the extension is `MonologExtension` | `src/MonologBundle.php` | monolog_bundle_test (no upstream test) |
