<?php
// MonologExtension on the oracle's Composer install (scripts/record.sh
// extension).
//
// Each case builds a container as the upstream tests do and records it
// after the build, or the exception:
// - "test": MonologExtensionTest::getContainer(): an
//   EnvPlaceholderParameterBag container with the case's definitions and
//   parameters, no optimization or removing passes, LoggerChannelPass,
//   MonologExtension::load() with the configs, then compile();
// - "load": a new ContainerBuilder with the case's definitions and
//   parameters, and MonologExtension::load() only;
// - "yaml": FixtureMonologExtensionTestCase::getContainer() on
//   tests/DependencyInjection/Fixtures/yml/<fixture>.yml.
//
// Records:
// - "versions": the installed versions of the packages the tree asks
//   Composer about;
// - "cases": [name, mode, configs (or the fixture name), definitions
//   ([id, class, arguments, autoconfigured]), parameters ([name, value]),
//   outcome], configs and values as lib/typed.php writes them; the
//   outcome is the container (definitions, aliases and parameters, as
//   services.php dumps them) or ["throws", class, message];
// - "classes": what PHP's reflection says of the classes the cases use,
//   in the form of symfony--symfony-rs's framework_bundle_kernel.php
//   (symfony_dependency_injection::recorded_classes).
//
// Output: crates/monolog-bundle/tests/data/extension.json

ini_set('display_errors', 'stderr');
error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
require '/oracle/vendor/autoload.php';
require __DIR__.'/lib/typed.php';
require __DIR__.'/lib/dump.php';

use Composer\InstalledVersions;
use Monolog\Handler\SyslogUdpHandler;
use Symfony\Bundle\MonologBundle\DependencyInjection\Compiler\LoggerChannelPass;
use Symfony\Bundle\MonologBundle\DependencyInjection\MonologExtension;
use Symfony\Component\Config\FileLocator;
use Symfony\Component\DependencyInjection\ContainerBuilder;
use Symfony\Component\DependencyInjection\Definition;
use Symfony\Component\DependencyInjection\Loader\YamlFileLoader;
use Symfony\Component\DependencyInjection\ParameterBag\EnvPlaceholderParameterBag;

$tests = '/work/upstream/symfony/monolog-bundle/tests';
spl_autoload_register(static function (string $class) use ($tests): void {
    $prefix = 'Symfony\\Bundle\\MonologBundle\\Tests\\';
    if (str_starts_with($class, $prefix)) {
        $file = $tests.'/'.str_replace('\\', '/', substr($class, \strlen($prefix))).'.php';
        if (is_file($file)) {
            require $file;
        }
    }
});

$h = static fn (array $handlers, array $extra = []): array => [['handlers' => $handlers] + $extra];
$main = static fn (array $handler): array => [['handlers' => ['main' => $handler]]];
$nested = ['type' => 'stream', 'path' => '/tmp/nested.log'];
$processor = 'Symfony\\Bundle\\MonologBundle\\Tests\\DependencyInjection\\Fixtures\\AsMonologProcessor\\';
$fixture = 'Symfony\\Bundle\\MonologBundle\\Tests\\DependencyInjection\\Fixtures\\';

// [mode, configs or fixture, definitions, parameters]
$cases = [
    // MonologExtensionTest
    'default' => ['test', $main(['type' => 'stream'])],
    'custom values' => ['test', $h(['custom' => ['type' => 'stream', 'path' => '/tmp/symfony.log', 'bubble' => false, 'level' => 'ERROR', 'file_permission' => '0666', 'use_locking' => true]])],
    'timezone' => ['test', $h(['main' => ['type' => 'stream']], ['timezone' => 'Europe/Paris'])],
    'nested handler' => ['test', $h([
        'custom' => ['type' => 'stream', 'path' => '/tmp/symfony.log', 'bubble' => false, 'level' => 'ERROR', 'file_permission' => '0666'],
        'nested' => ['type' => 'stream', 'path' => '/tmp/symfony.log', 'bubble' => false, 'level' => 'ERROR', 'file_permission' => '0666', 'nested' => true],
    ])],
    'group with disabled member' => ['test', $h([
        'main' => ['type' => 'group', 'members' => ['enabled_member', 'disabled_member']],
        'enabled_member' => ['type' => 'stream', 'path' => '/tmp/symfony.log'],
        'disabled_member' => ['type' => 'stream', 'path' => '/tmp/symfony.log', 'enabled' => false],
    ])],
    'service handler' => ['test', $h(['custom' => ['type' => 'service', 'id' => 'some.service.id']]), [['some.service.id', 'stdClass', ['foo', false], false]]],
    'nested service handler' => ['test', $h(['custom' => ['type' => 'service', 'id' => 'some.service.id', 'nested' => true]]), [['some.service.id', 'stdClass', ['foo', false], false]]],
    'invalid handler' => ['load', $main(['type' => 'invalid_handler'])],
    'fingers_crossed without handler' => ['load', $main(['type' => 'fingers_crossed'])],
    'gelf without publisher' => ['load', $h(['gelf' => ['type' => 'gelf']])],
    'debug name' => ['load', $h(['debug' => ['type' => 'stream']])],
    'syslog logopts' => ['test', $main(['type' => 'syslog', 'logopts' => \LOG_CONS])],
    'syslogudp' => ['test', $h(['syslogudp' => ['type' => 'syslogudp', 'host' => '127.0.0.1', 'port' => 514, 'facility' => 'USER', 'level' => 'ERROR', 'ident' => null, 'rfc' => SyslogUdpHandler::RFC5424]])],
    'rollbar token' => ['test', $main(['type' => 'rollbar', 'token' => 'MY_TOKEN'])],
    'rollbar id' => ['test', $main(['type' => 'rollbar', 'id' => 'my_rollbar_id']), [['my_rollbar_id', 'Monolog\\Handler\\RollbarHandler', [], false]]],
    'rollbar config' => ['test', $main(['type' => 'rollbar', 'token' => 'T/é', 'config' => ['environment' => 'prod', 'code_version' => 3]])],
    'socket without connection_string' => ['test', $h(['socket' => ['type' => 'socket']])],
    'socket' => ['test', $h(['socket' => ['type' => 'socket', 'timeout' => 1, 'persistent' => true, 'connection_string' => 'localhost:50505', 'connection_timeout' => '0.6']])],
    'loggly without token' => ['test', $h(['loggly' => ['type' => 'loggly']])],
    'loggly invalid tags' => ['test', $h(['loggly' => ['type' => 'loggly', 'token' => 'abc', 'tags' => 'x, 1zone ,www.loggly.com,-us,apache$']])],
    'loggly' => ['test', $h(['loggly' => ['type' => 'loggly', 'token' => 'abc']])],
    'loggly tags' => ['test', $h(['loggly' => ['type' => 'loggly', 'token' => 'abc', 'tags' => [' ', 'foo', '', 'bar']]])],
    'fingers_crossed excluded_http_codes' => ['test', $h([
        'main' => ['type' => 'fingers_crossed', 'handler' => 'nested', 'excluded_http_codes' => [403, 404, [405 => ['^/foo', '^/bar']]]],
        'nested' => ['type' => 'stream', 'path' => '/tmp/symfony.log'],
    ]), [['request_stack', 'Symfony\\Component\\HttpFoundation\\RequestStack', [], false]]],
    'browser_console parameter level' => ['load', $main(['type' => 'browser_console', 'level' => '%log_level%']), [], [['%log_level%', 'info']]],
    'stream envvar level' => ['load', $main(['type' => 'stream', 'level' => '%env(LOG_LEVEL)%']), [], [['%env(LOG_LEVEL)%', '400']]],
    'stream envvar null level' => ['load', $main(['type' => 'stream', 'level' => '%env(LOG_LEVEL)%']), [], [['%env(LOG_LEVEL)%', null]]],
    'processor autoconfiguration' => ['test', [], [['processor.uid', 'Monolog\\Processor\\UidProcessor', [], true]]],
    'AsMonologProcessor redeclared method' => ['test', [], [[$processor.'RedeclareMethodProcessor', $processor.'RedeclareMethodProcessor', [], true]]],
    'AsMonologProcessor priority' => ['test', [], [[$processor.'FooProcessorWithPriority', $processor.'FooProcessorWithPriority', [], true]]],
    'WithMonologChannel' => ['test', [], [[$fixture.'ServiceWithChannel', $fixture.'ServiceWithChannel', [], true]]],
    'WithMonologChannel on arguments' => ['test', [], [[$fixture.'ServiceWithChannelOnArgument', $fixture.'ServiceWithChannelOnArgument', [], true]]],
    'elasticsearch and elastica hosts' => ['load', $h([
        'es_handler' => ['type' => 'elastic_search', 'elasticsearch' => ['hosts' => ['es:9200']], 'index' => 'my-index', 'document_type' => 'my-type'],
        'elastica_handler' => ['type' => 'elastica', 'elasticsearch' => ['hosts' => ['es:9200']], 'index' => 'my-index', 'document_type' => 'my-type'],
    ]), [['elasticsearch.client', 'Elasticsearch\\Client', [], false], ['elastica.client', 'Elastica\\Client', [], false]]],
    'elasticsearch and elastica host and user' => ['load', $h([
        'es_handler' => ['type' => 'elastic_search', 'elasticsearch' => ['host' => 'es', 'user' => 'u', 'password' => 'p:w']],
        'elastica_handler' => ['type' => 'elastica', 'elasticsearch' => ['host' => 'es', 'port' => 9201, 'transport' => 'Https', 'user' => 'u', 'password' => 'p:w'], 'ignore_error' => true],
    ])],
    'elasticsearch id' => ['load', $h([
        'es_handler' => ['type' => 'elastic_search', 'elasticsearch' => 'es.client'],
        'elastica_handler' => ['type' => 'elastica', 'elasticsearch' => ['id' => 'elastica.client']],
    ])],
    'mongodb' => ['load', $main(['type' => 'mongodb', 'mongodb' => ['id' => 'mongodb.client']])],
    'base_path' => ['test', $main(['type' => 'stream', 'path' => '/tmp/symfony.log', 'base_path' => '/var/www/project'])],
    'base_path and include_stacktraces' => ['test', $main(['type' => 'stream', 'path' => '/tmp/symfony.log', 'base_path' => '/var/www/project', 'include_stacktraces' => true])],
    'include_stacktraces' => ['test', $main(['type' => 'stream', 'path' => '/tmp/symfony.log', 'include_stacktraces' => true])],

    // every other handler type
    'console' => ['test', $main(['type' => 'console', 'verbosity_levels' => ['VERBOSITY_NORMAL' => 'NOTICE'], 'console_formatter_options' => ['format' => '%message%'], 'channels' => ['!event']])],
    'chromephp and firephp' => ['test', $h(['chrome' => ['type' => 'chromephp'], 'fire' => ['type' => 'firephp', 'level' => 'info']])],
    'gelf publisher id' => ['test', $main(['type' => 'gelf', 'publisher' => ['id' => 'gelf.publisher']])],
    'gelf publisher hostname' => ['load', $main(['type' => 'gelf', 'publisher' => ['hostname' => 'localhost']])],
    'telegram' => ['test', $main(['type' => 'telegram', 'token' => 't', 'channel' => '@c', 'parse_mode' => 'HTML', 'disable_webpage_preview' => true, 'split_long_messages' => true, 'delay_between_messages' => true, 'topic' => 3])],
    'redis id' => ['test', $main(['type' => 'redis', 'redis' => ['id' => 'redis.client', 'key_name' => 'logs']])],
    'predis id' => ['test', $main(['type' => 'predis', 'redis' => 'predis.client'])],
    'redis host' => ['load', $main(['type' => 'redis', 'redis' => ['host' => 'localhost']])],
    'predis host' => ['load', $main(['type' => 'predis', 'redis' => ['host' => 'localhost']])],
    'rotating_file' => ['test', $main(['type' => 'rotating_file', 'path' => '/tmp/r.log', 'max_files' => 7, 'filename_format' => '{date}-{filename}', 'date_format' => 'Y-m'])],
    'fingers_crossed' => ['test', $h(['main' => ['type' => 'fingers_crossed', 'handler' => 'nested', 'action_level' => 'error', 'buffer_size' => 30, 'stop_buffering' => false, 'passthru_level' => 'notice'], 'nested' => $nested])],
    'fingers_crossed activation_strategy' => ['test', $h(['main' => ['type' => 'fingers_crossed', 'handler' => 'nested', 'activation_strategy' => 'my.strategy', 'excluded_http_codes' => [404]], 'nested' => $nested])],
    'fingers_crossed excluded_404s' => ['load', $h(['main' => ['type' => 'fingers_crossed', 'handler' => 'nested', 'excluded_404s' => ['^/foo']], 'nested' => $nested])],
    'filter accepted_levels' => ['test', $h(['main' => ['type' => 'filter', 'handler' => 'nested', 'accepted_levels' => ['warning', 'error']], 'nested' => $nested])],
    'filter min and max' => ['test', $h(['main' => ['type' => 'filter', 'handler' => 'nested', 'min_level' => 'info', 'max_level' => 'error'], 'nested' => $nested])],
    'buffer' => ['test', $h(['main' => ['type' => 'buffer', 'handler' => 'nested', 'buffer_size' => 10, 'flush_on_overflow' => true], 'nested' => $nested])],
    'deduplication' => ['test', $h(['main' => ['type' => 'deduplication', 'handler' => 'nested'], 'nested' => $nested])],
    'deduplication store' => ['test', $h(['main' => ['type' => 'deduplication', 'handler' => 'nested', 'store' => '/tmp/dedup', 'deduplication_level' => 'critical', 'time' => 30], 'nested' => $nested])],
    'whatfailuregroup' => ['test', $h(['main' => ['type' => 'whatfailuregroup', 'members' => ['a', 'b']], 'a' => $nested, 'b' => ['type' => 'null']])],
    'fallbackgroup' => ['test', $h(['main' => ['type' => 'fallbackgroup', 'members' => ['a', 'b'], 'bubble' => false], 'a' => $nested, 'b' => ['type' => 'noop']])],
    'syslogudp defaults' => ['test', $main(['type' => 'syslogudp', 'host' => 'h'])],
    'native_mailer' => ['test', $main(['type' => 'native_mailer', 'to_email' => 'a@b.c', 'from_email' => 'd@e.f', 'subject' => 'S', 'headers' => ['X: y'], 'parameters' => ['-f x']])],
    'symfony_mailer' => ['test', $main(['type' => 'symfony_mailer', 'to_email' => ['a@b.c', 'g@h.i'], 'from_email' => 'd@e.f', 'subject' => 'S'])],
    'symfony_mailer prototype method' => ['test', $main(['type' => 'symfony_mailer', 'mailer' => 'my.mailer', 'email_prototype' => ['id' => 'proto', 'method' => 'create']])],
    'symfony_mailer prototype id' => ['test', $main(['type' => 'symfony_mailer', 'email_prototype' => 'proto'])],
    'pushover' => ['test', $main(['type' => 'pushover', 'token' => 't', 'user' => 'u', 'title' => 'T', 'timeout' => 2, 'connection_timeout' => 3])],
    'slack' => ['test', $main(['type' => 'slack', 'token' => 't', 'channel' => '#c', 'timeout' => 2.5, 'exclude_fields' => ['context.x']])],
    'slackwebhook' => ['test', $main(['type' => 'slackwebhook', 'webhook_url' => 'https://h/x', 'channel' => '#c', 'include_extra' => true])],
    'cube' => ['test', $main(['type' => 'cube', 'url' => 'udp://localhost:1180'])],
    'amqp' => ['test', $main(['type' => 'amqp', 'exchange' => 'my.exchange', 'exchange_name' => 'logs'])],
    'error_log' => ['test', $main(['type' => 'error_log', 'message_type' => 4, 'expand_newlines' => true])],
    'logentries' => ['test', $main(['type' => 'logentries', 'token' => 't', 'use_ssl' => false, 'timeout' => 1, 'connection_timeout' => 2])],
    'insightops' => ['test', $main(['type' => 'insightops', 'token' => 't'])],
    'insightops region' => ['test', $main(['type' => 'insightops', 'token' => 't', 'region' => 'eu'])],
    'flowdock' => ['test', $main(['type' => 'flowdock', 'token' => 't', 'source' => 'src', 'from_email' => 'a@b.c'])],
    'flowdock formatter' => ['test', $main(['type' => 'flowdock', 'token' => 't', 'source' => 'src', 'from_email' => 'a@b.c', 'formatter' => 'my.formatter'])],
    'newrelic' => ['test', $main(['type' => 'newrelic', 'app_name' => 'app'])],
    'server_log' => ['test', $main(['type' => 'server_log', 'host' => '0:9911'])],
    'sampling' => ['test', $h(['main' => ['type' => 'sampling', 'handler' => 'nested', 'factor' => 5], 'nested' => $nested])],
    'test null noop' => ['test', $h(['t' => ['type' => 'test'], 'n' => ['type' => 'null', 'level' => 'error'], 'o' => ['type' => 'noop', 'bubble' => false]])],

    // options shared by the types
    'formatter' => ['test', $main(['type' => 'stream', 'formatter' => 'my.formatter'])],
    'nested option' => ['test', $h(['main' => ['type' => 'stream', 'nested' => true], 'other' => ['type' => 'stream']])],
    'psr processor arguments' => ['test', $h([
        'a' => ['type' => 'stream', 'process_psr_3_messages' => ['date_format' => 'Y']],
        'b' => ['type' => 'stream', 'process_psr_3_messages' => ['remove_used_context_fields' => true]],
        'c' => ['type' => 'stream', 'process_psr_3_messages' => false],
        'd' => ['type' => 'stream', 'process_psr_3_messages' => ['date_format' => 'Y']],
    ])],
    'psr processor on a wrapper' => ['test', $h(['main' => ['type' => 'buffer', 'handler' => 'nested', 'process_psr_3_messages' => true], 'nested' => $nested])],
    'priorities and channels' => ['test', $h([
        'a' => ['type' => 'stream', 'priority' => 2, 'channels' => ['foo']],
        'b' => ['type' => 'stream', 'channels' => ['!foo', '!bar']],
        'c' => ['type' => 'stream', 'priority' => 2],
        'd' => ['type' => 'stream', 'priority' => -1, 'channels' => 'baz'],
    ], ['channels' => ['foo', 'bar', 'baz']])],
    'use_microseconds' => ['test', $h(['main' => ['type' => 'stream']], ['use_microseconds' => false])],
    'no handlers' => ['test', [[]]],
    'no configs' => ['load', []],
    'disabled only' => ['test', $main(['type' => 'stream', 'enabled' => false])],
    'group member missing' => ['load', $main(['type' => 'group', 'members' => ['nope']])],

    // FixtureMonologExtensionTestCase (YamlMonologExtensionTest)
    'yaml multiple_handlers' => ['yaml', 'multiple_handlers'],
    'yaml overwriting' => ['yaml', 'overwriting'],
    'yaml new_at_end' => ['yaml', 'new_at_end'],
    'yaml new_and_priority' => ['yaml', 'new_and_priority'],
    'yaml handlers_with_channels' => ['yaml', 'handlers_with_channels'],
    'yaml server_log' => ['yaml', 'server_log'],
    'yaml parameterized_handlers' => ['yaml', 'parameterized_handlers'],
    'yaml process_psr_3_messages_null' => ['yaml', 'process_psr_3_messages_null'],
    'yaml handlers' => ['yaml', 'handlers'],
    'yaml process_psr_3_messages_disabled' => ['yaml', 'process_psr_3_messages_disabled'],
    'yaml process_psr_3_messages_with_arguments' => ['yaml', 'process_psr_3_messages_with_arguments'],
    'yaml native_mailer' => ['yaml', 'native_mailer'],
    'yaml type_null' => ['yaml', 'type_null'],
    'yaml enabled_handlers' => ['yaml', 'enabled_handlers'],
    'yaml mongodb' => ['yaml', 'mongodb'],
];

$dumpContainer = static function (ContainerBuilder $c) use ($value, $definition): array {
    $definitions = [];
    foreach ($c->getDefinitions() as $id => $d) {
        if ('service_container' === $id) {
            continue;
        }
        $definitions[] = ['id' => $id] + $definition($d, $id);
    }
    $aliases = [];
    foreach ($c->getAliases() as $id => $a) {
        if ('Psr\Container\ContainerInterface' === $id || 'Symfony\Component\DependencyInjection\ContainerInterface' === $id) {
            continue;
        }
        $aliases[] = [$id, (string) $a, $a->isPublic(), $a->isDeprecated() ? array_values($a->getDeprecation($id)) : null];
    }
    $parameters = [];
    foreach ($c->getParameterBag()->all() as $name => $v) {
        $parameters[] = [$name, $value($v)];
    }

    return ['definitions' => $definitions, 'aliases' => $aliases, 'parameters' => $parameters];
};

$build = static function (string $mode, array|string $configs, array $definitions, array $parameters) use ($tests): ContainerBuilder {
    if ('yaml' === $mode) {
        $container = new ContainerBuilder();
        $container->registerExtension(new MonologExtension());
        (new YamlFileLoader($container, new FileLocator($tests.'/DependencyInjection/Fixtures/yml')))->load($configs.'.yml');
        $container->getCompilerPassConfig()->setOptimizationPasses([]);
        $container->getCompilerPassConfig()->setRemovingPasses([]);
        $container->addCompilerPass(new LoggerChannelPass());
        $container->compile();

        return $container;
    }

    $container = 'test' === $mode ? new ContainerBuilder(new EnvPlaceholderParameterBag()) : new ContainerBuilder();
    foreach ($parameters as [$name, $v]) {
        $container->setParameter($name, $v);
    }
    foreach ($definitions as [$id, $class, $arguments, $autoconfigured]) {
        $container->setDefinition($id, (new Definition($class, $arguments))->setAutoconfigured($autoconfigured));
    }
    if ('test' === $mode) {
        $container->getCompilerPassConfig()->setOptimizationPasses([]);
        $container->getCompilerPassConfig()->setRemovingPasses([]);
        $container->addCompilerPass(new LoggerChannelPass());
    }
    (new MonologExtension())->load($configs, $container);
    if ('test' === $mode) {
        $container->compile();
    }

    return $container;
};

$out = [];
foreach ($cases as $name => $case) {
    [$mode, $configs] = $case;
    $definitions = $case[2] ?? [];
    $parameters = $case[3] ?? [];
    try {
        $outcome = $dumpContainer($build($mode, $configs, $definitions, $parameters));
    } catch (\Throwable $e) {
        $outcome = ['throws', $e::class, $e->getMessage()];
    }
    $out[] = [
        $name,
        $mode,
        'yaml' === $mode ? $configs : typed_value($configs),
        array_map(static fn ($d) => [$d[0], $d[1], typed_value($d[2]), $d[3]], $definitions),
        array_map(static fn ($p) => [$p[0], typed_value($p[1])], $parameters),
        $outcome,
    ];
}

// The classes the cases name: the handler classes of every type (through
// the extension's own map), the fixtures, and their ancestors.
$getHandlerClassByType = new \ReflectionMethod(MonologExtension::class, 'getHandlerClassByType');
$names = [];
foreach (['stream', 'console', 'group', 'buffer', 'deduplication', 'rotating_file', 'syslog', 'syslogudp', 'null', 'test', 'gelf', 'rollbar', 'flowdock', 'browser_console', 'firephp', 'chromephp', 'native_mailer', 'symfony_mailer', 'socket', 'pushover', 'newrelic', 'slack', 'slackwebhook', 'cube', 'amqp', 'error_log', 'loggly', 'logentries', 'whatfailuregroup', 'fingers_crossed', 'filter', 'mongodb', 'telegram', 'server_log', 'redis', 'predis', 'insightops', 'sampling', 'elastica', 'elastic_search', 'fallbackgroup', 'noop'] as $type) {
    $names[] = $getHandlerClassByType->invoke(new MonologExtension(), $type);
}
array_push(
    $names,
    'Monolog\\Logger',
    'Monolog\\ResettableInterface',
    'Monolog\\Processor\\ProcessorInterface',
    'Monolog\\Processor\\UidProcessor',
    'Monolog\\Processor\\PsrLogMessageProcessor',
    'Monolog\\Handler\\HandlerInterface',
    'Monolog\\Handler\\FingersCrossed\\ErrorLevelActivationStrategy',
    'Monolog\\Attribute\\AsMonologProcessor',
    'Monolog\\Attribute\\WithMonologChannel',
    'Symfony\\Bridge\\Monolog\\Logger',
    'Symfony\\Bridge\\Monolog\\Processor\\TokenProcessor',
    'Symfony\\Bridge\\Monolog\\Handler\\FingersCrossed\\HttpCodeActivationStrategy',
    'Symfony\\Bundle\\MonologBundle\\DependencyInjection\\FormatterConfigurator',
    'Symfony\\Component\\HttpFoundation\\RequestStack',
    'Psr\\Log\\LoggerInterface',
    'stdClass',
    $processor.'RedeclareMethodProcessor',
    $processor.'FooProcessorWithPriority',
    $fixture.'ServiceWithChannel',
    $fixture.'ServiceWithChannelOnArgument',
);

function attributes_of(array $attributes): array
{
    $list = [];
    foreach ($attributes as $attribute) {
        try {
            $arguments = typed_value($attribute->getArguments());
        } catch (\Throwable $e) {
            $arguments = ['unsupported', $e->getMessage()];
        }
        $list[] = [$attribute->getName(), $arguments];
    }

    return $list;
}

function type_of(?\ReflectionType $type): ?string
{
    return null === $type ? null : (string) $type;
}

function visibility(\ReflectionMethod|\ReflectionProperty $member): string
{
    return $member->isPublic() ? 'public' : ($member->isProtected() ? 'protected' : 'private');
}

$root = static fn (string $s): string => str_replace(['/oracle/vendor', '/work/upstream/symfony/monolog-bundle'], ['ROOT/vendor', 'ROOT/project'], $s);
$seen = [];
$classes = [];
$queue = array_values(array_filter($names, static fn ($n) => class_exists($n) || interface_exists($n)));
while ($queue) {
    $name = array_shift($queue);
    if (isset($seen[strtolower($name)])) {
        continue;
    }
    $seen[strtolower($name)] = true;
    $r = new \ReflectionClass($name);
    $kind = $r->isEnum() ? 'enum' : ($r->isInterface() ? 'interface' : ($r->isTrait() ? 'trait' : 'class'));
    $parent = $r->getParentClass() ?: null;
    $interfaces = $r->isInterface() ? $r->getInterfaceNames() : array_values(array_diff($r->getInterfaceNames(), $parent?->getInterfaceNames() ?? []));
    foreach ([...$interfaces, ...$r->getTraitNames(), ...($parent ? [$parent->name] : [])] as $ancestor) {
        $queue[] = $ancestor;
    }
    if ($r->isInternal()) {
        $classes[] = ['name' => $r->name, 'kind' => $kind, 'internal' => true, 'parent' => $parent?->name, 'interfaces' => $interfaces];
        continue;
    }
    $methods = [];
    foreach ($r->getMethods() as $method) {
        if ($method->class !== $r->name) {
            continue;
        }
        $parameters = [];
        foreach ($method->getParameters() as $p) {
            $default = null;
            if ($p->isDefaultValueAvailable()) {
                try {
                    $default = typed_value($p->getDefaultValue());
                } catch (\Throwable $e) {
                    $default = ['unsupported', $e->getMessage()];
                }
            }
            $parameters[] = [
                'name' => $p->name,
                'type' => type_of($p->getType()),
                'default' => $default,
                'optional' => $p->isOptional(),
                'variadic' => $p->isVariadic(),
                'reference' => $p->isPassedByReference(),
                'attributes' => attributes_of($p->getAttributes()),
            ];
        }
        $methods[] = [
            'name' => $method->name,
            'returns' => null,
            'visibility' => visibility($method),
            'static' => $method->isStatic(),
            'abstract' => $method->isAbstract(),
            'parameters' => $parameters,
            'return' => type_of($method->getReturnType()),
            'doc' => null,
            'attributes' => attributes_of($method->getAttributes()),
        ];
    }
    $properties = [];
    foreach ($r->getProperties() as $property) {
        if ($property->class !== $r->name) {
            continue;
        }
        $properties[] = [
            'name' => $property->name,
            'visibility' => visibility($property),
            'static' => $property->isStatic(),
            'readonly' => $property->isReadOnly(),
            'type' => type_of($property->getType()),
            'attributes' => attributes_of($property->getAttributes()),
            'default' => null,
        ];
    }
    $classes[] = [
        'name' => $r->name,
        'kind' => $kind,
        'internal' => false,
        'file' => $root($r->getFileName()),
        'abstract' => $r->isAbstract() && !$r->isInterface() && !$r->isTrait(),
        'final' => $r->isFinal(),
        'parent' => $parent?->name,
        'interfaces' => $interfaces,
        'traits' => $r->getTraitNames(),
        'doc' => null,
        'attributes' => attributes_of($r->getAttributes()),
        'methods' => $methods,
        'properties' => $properties,
        'constants' => [],
    ];
}
usort($classes, static fn ($a, $b) => strcmp($a['name'], $b['name']));

echo json_encode([
    'versions' => ['symfony/monolog-bridge' => InstalledVersions::getVersion('symfony/monolog-bridge')],
    'cases' => $out,
    'classes' => $classes,
], \JSON_UNESCAPED_SLASHES | \JSON_UNESCAPED_UNICODE | \JSON_THROW_ON_ERROR), "\n";
