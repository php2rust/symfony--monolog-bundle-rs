<?php
// MonologBundle in a compiled container that runs (scripts/record.sh
// run_time): each case is a `monolog` configuration, more services and
// the records that are logged.
//
// Records for each case its configuration, services and records, and the
// files that the handlers wrote after HandlerLifecycleManager::close().
// "DIR" stands for the directory of the files, "TIME" for a date and time
// and "DATE" for a date.
//
// Output: crates/monolog-bundle/tests/data/run_time.json

ini_set('display_errors', 'stderr');
error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
date_default_timezone_set('UTC');
require '/oracle/vendor/autoload.php';

use Symfony\Bundle\MonologBundle\MonologBundle;
use Symfony\Component\DependencyInjection\Alias;
use Symfony\Component\DependencyInjection\ContainerBuilder;
use Symfony\Component\DependencyInjection\Definition;

$stream = ['type' => 'stream', 'path' => 'DIR/app.log'];
$line = ['line' => ['class' => 'Monolog\Formatter\LineFormatter', 'arguments' => ["%%channel%%.%%level_name%%: %%message%% %%context%% %%extra%%\n"]]];
$records = [
    ['app', 'debug', 'Start of {name}', ['name' => 'the program']],
    ['app', 'info', 'A list', ['list' => [1, 2.5, null, true], 'name' => 'é']],
    ['app', 'error', 'It failed', ['code' => 3]],
    ['app', 'notice', 'After the error', []],
];

$cases = [
    'stream' => [['handlers' => ['main' => $stream]], [], $records],
    'level' => [['handlers' => ['main' => $stream + ['level' => 'notice', 'formatter' => 'line']]], $line, $records],
    'no_interpolation' => [['handlers' => ['main' => $stream + ['formatter' => 'line', 'process_psr_3_messages' => false]]], $line, $records],
    'used_context_removed' => [['handlers' => ['main' => $stream + ['formatter' => 'line', 'process_psr_3_messages' => ['remove_used_context_fields' => true]]]], $line, $records],
    'fingers_crossed' => [['handlers' => [
        'main' => ['type' => 'fingers_crossed', 'action_level' => 'error', 'handler' => 'nested'],
        'nested' => $stream + ['formatter' => 'line'],
    ]], $line, $records],
    'fingers_crossed_not_activated' => [['handlers' => [
        'main' => ['type' => 'fingers_crossed', 'action_level' => 'critical', 'handler' => 'nested', 'passthru_level' => 'notice'],
        'nested' => $stream + ['formatter' => 'line'],
    ]], $line, $records],
    'fingers_crossed_small_buffer' => [['handlers' => [
        'main' => ['type' => 'fingers_crossed', 'action_level' => 'error', 'handler' => 'nested', 'buffer_size' => 1, 'stop_buffering' => false],
        'nested' => $stream + ['formatter' => 'line'],
    ]], $line, $records],
    'filter' => [['handlers' => [
        'main' => ['type' => 'filter', 'min_level' => 'info', 'max_level' => 'notice', 'handler' => 'nested'],
        'nested' => $stream + ['formatter' => 'line'],
    ]], $line, $records],
    'filter_list' => [['handlers' => [
        'main' => ['type' => 'filter', 'accepted_levels' => ['debug', 'error'], 'handler' => 'nested'],
        'nested' => $stream + ['formatter' => 'line'],
    ]], $line, $records],
    'buffer' => [['handlers' => [
        'main' => ['type' => 'buffer', 'buffer_size' => 2, 'level' => 'info', 'handler' => 'nested'],
        'nested' => $stream + ['formatter' => 'line'],
    ]], $line, $records],
    'buffer_flushed' => [['handlers' => [
        'main' => ['type' => 'buffer', 'buffer_size' => 2, 'flush_on_overflow' => true, 'handler' => 'nested'],
        'nested' => $stream + ['formatter' => 'line'],
    ]], $line, $records],
    'deduplication' => [['handlers' => [
        'main' => ['type' => 'deduplication', 'store' => 'DIR/store', 'handler' => 'nested'],
        'nested' => $stream + ['formatter' => 'line'],
    ]], $line, $records],
    'group' => [['handlers' => [
        'main' => ['type' => 'group', 'members' => ['first', 'second'], 'formatter' => 'line'],
        'first' => $stream,
        'second' => ['type' => 'stream', 'path' => 'DIR/errors.log', 'level' => 'error'],
    ]], $line, $records],
    'whatfailuregroup' => [['handlers' => [
        'main' => ['type' => 'whatfailuregroup', 'members' => ['first', 'second']],
        'first' => ['type' => 'stream', 'path' => '/proc/none/app.log'],
        'second' => $stream + ['formatter' => 'line'],
    ]], $line, $records],
    'fallbackgroup' => [['handlers' => [
        'main' => ['type' => 'fallbackgroup', 'members' => ['first', 'second']],
        'first' => ['type' => 'stream', 'path' => '/proc/none/app.log'],
        'second' => $stream + ['formatter' => 'line'],
    ]], $line, $records],
    'rotating_file' => [['handlers' => ['main' => ['type' => 'rotating_file', 'path' => 'DIR/app.log', 'max_files' => 3, 'filename_format' => '{date}.{filename}', 'date_format' => 'Y-m-d', 'formatter' => 'line']]], $line, $records],
    'bubble' => [['handlers' => [
        'first' => ['type' => 'stream', 'path' => 'DIR/errors.log', 'level' => 'error', 'bubble' => false, 'formatter' => 'line'],
        'second' => $stream + ['formatter' => 'line'],
    ]], $line, $records],
    'null' => [['handlers' => [
        'first' => ['type' => 'null', 'level' => 'error'],
        'second' => $stream + ['formatter' => 'line'],
    ]], $line, $records],
    'channels' => [['channels' => ['security', 'mail'], 'handlers' => [
        'security' => ['type' => 'stream', 'path' => 'DIR/security.log', 'channels' => ['security'], 'formatter' => 'line'],
        'others' => $stream + ['channels' => ['!security'], 'formatter' => 'line'],
    ]], $line, [['app', 'info', 'one', []], ['security', 'alert', 'two', []], ['mail', 'warning', 'three', []]]],
    'json' => [['handlers' => ['main' => $stream + ['formatter' => 'json']]], ['json' => ['class' => 'Monolog\Formatter\JsonFormatter']], $records],
    'logstash' => [['handlers' => ['main' => $stream + ['formatter' => 'logstash']]], ['logstash' => ['class' => 'Monolog\Formatter\LogstashFormatter', 'arguments' => ['app', 'host', 'e', 'c']]], $records],
    'stacktraces' => [['handlers' => ['main' => $stream + ['include_stacktraces' => true]]], [], [['app', 'info', "two\nlines", ['text' => "a\nb"]]]],
    'no_stacktraces' => [['handlers' => ['main' => $stream]], [], [['app', 'info', "two\nlines", ['text' => "a\nb"]]]],
    'processors' => [['handlers' => ['main' => $stream + ['formatter' => 'line']]], $line + [
        'tag' => ['class' => 'Monolog\Processor\TagProcessor', 'arguments' => [['one', 'two']], 'tags' => ['monolog.processor' => []]],
        'tag_of_handler' => ['class' => 'Monolog\Processor\TagProcessor', 'arguments' => [['three']], 'tags' => ['monolog.processor' => ['handler' => 'main', 'channel' => null]]],
    ], $records],
];

$out = [];
foreach ($cases as $name => [$config, $services, $records]) {
    $dir = sys_get_temp_dir().'/'.$name;
    mkdir($dir);
    $replace = static function (mixed $value) use (&$replace, $dir) {
        return is_array($value) ? array_map($replace, $value) : (is_string($value) ? str_replace('DIR', $dir, $value) : $value);
    };

    $container = new ContainerBuilder();
    $container->setParameter('kernel.debug', false);
    $container->setParameter('kernel.environment', 'prod');
    $container->setParameter('kernel.project_dir', $dir);
    $container->setParameter('kernel.cache_dir', $dir);
    $container->setParameter('kernel.logs_dir', $dir);
    $bundle = new MonologBundle();
    $container->registerExtension($bundle->getContainerExtension());
    $container->loadFromExtension('monolog', $replace($config));
    foreach ($services as $id => $service) {
        $definition = new Definition($service['class'], $service['arguments'] ?? []);
        foreach ($service['tags'] ?? [] as $tag => $attributes) {
            $definition->addTag($tag, $attributes);
        }
        $container->setDefinition($id, $definition);
    }
    $bundle->build($container);
    foreach (array_unique(array_column($records, 0)) as $channel) {
        $container->setAlias("test.$channel", new Alias('app' === $channel ? 'monolog.logger' : "monolog.logger.$channel", true));
    }
    $container->compile();
    foreach ($records as [$channel, $level, $message, $context]) {
        $container->get("test.$channel")->log($level, $message, $context);
    }
    $container->get('monolog.handler_lifecycle_manager')->close();

    $files = [];
    foreach (glob("$dir/*") as $file) {
        $clean = static fn (string $text) => preg_replace(
            ['/\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+(\+00:00|Z)/', '/\d{4}-\d\d-\d\d/', '/^\d{10}:/m'],
            ['TIME', 'DATE', 'TIME:'],
            str_replace($dir, 'DIR', $text),
        );
        $files[$clean(basename($file))] = $clean(file_get_contents($file));
    }
    $out[$name] = ['config' => $config, 'services' => $services, 'records' => $records, 'files' => $files];
}

echo json_encode($out, \JSON_PRETTY_PRINT | \JSON_UNESCAPED_SLASHES | \JSON_UNESCAPED_UNICODE | \JSON_THROW_ON_ERROR), "\n";
