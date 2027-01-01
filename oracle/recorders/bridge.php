<?php
// The classes of symfony/monolog-bridge that MonologBundle configures, in
// a compiled container with an event dispatcher (scripts/record.sh
// bridge).
//
// Each case is a `monolog` configuration, more services, the path of the
// main request, and steps: a command that starts with a verbosity, a
// command that ends, or a record that is logged. A "status" in the context
// of a record stands for an HttpException with that code. Records what the
// console got and the files that the handlers wrote. "DIR" stands for the
// directory of the files and "TIME" for a time.
//
// Output: crates/monolog-bundle/tests/data/bridge.json

ini_set('display_errors', 'stderr');
error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
date_default_timezone_set('UTC');
require '/oracle/vendor/autoload.php';

use Symfony\Bundle\MonologBundle\MonologBundle;
use Symfony\Component\Console\Command\Command;
use Symfony\Component\Console\ConsoleEvents;
use Symfony\Component\Console\Event\ConsoleCommandEvent;
use Symfony\Component\Console\Event\ConsoleTerminateEvent;
use Symfony\Component\Console\Input\ArrayInput;
use Symfony\Component\Console\Output\BufferedOutput;
use Symfony\Component\DependencyInjection\Alias;
use Symfony\Component\DependencyInjection\ContainerBuilder;
use Symfony\Component\DependencyInjection\Definition;
use Symfony\Component\EventDispatcher\DependencyInjection\RegisterListenersPass;
use Symfony\Component\EventDispatcher\EventDispatcher;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\HttpFoundation\RequestStack;
use Symfony\Component\HttpKernel\Exception\HttpException;

$log = static fn (string $level, string $message, array $context = []): array => ['log', $level, $message, $context];
$levels = [$log('debug', 'Debug {name}', ['name' => 'x']), $log('info', 'Info'), $log('notice', 'Notice', ['list' => [1, 'two']]), $log('warning', 'Warning'), $log('error', 'Error'), $log('critical', 'Critical')];
$commandWith = static fn (int $verbosity): array => [$log('error', 'Before'), ['command', $verbosity], ...$levels, ['terminate'], $log('error', 'After')];
$console = ['handlers' => ['console' => ['type' => 'console']]];
$codes = static fn (array $codes): array => ['handlers' => [
    'main' => ['type' => 'fingers_crossed', 'action_level' => 'error', 'handler' => 'nested', 'excluded_http_codes' => $codes],
    'nested' => ['type' => 'stream', 'path' => 'DIR/app.log', 'formatter' => 'line'],
]];
$line = ['line' => ['class' => 'Monolog\Formatter\LineFormatter', 'arguments' => ["%%level_name%%: %%message%%\n"]]];
$failure = static fn (int $status): array => [$log('info', 'Request'), $log('error', 'Failure', ['status' => $status])];

$cases = [
    'quiet' => [$console, [], null, $commandWith(16)],
    'normal' => [$console, [], null, $commandWith(32)],
    'verbose' => [$console, [], null, $commandWith(64)],
    'very_verbose' => [$console, [], null, $commandWith(128)],
    'debug' => [$console, [], null, $commandWith(256)],
    'silent' => [$console, [], null, $commandWith(8)],
    'verbosity_levels' => [['handlers' => ['console' => ['type' => 'console', 'verbosity_levels' => ['VERBOSITY_NORMAL' => 'info']]]], [], null, $commandWith(32)],
    'formatter_options' => [['handlers' => ['console' => ['type' => 'console', 'console_formatter_options' => ['format' => "%%level_name%% %%message%%%%context%%\n", 'level_name_format' => '[%s]']]]], [], null, $commandWith(128)],
    'formatter_service' => [['handlers' => ['console' => ['type' => 'console', 'formatter' => 'console_line']]], [
        'console_line' => ['class' => 'Symfony\Bridge\Monolog\Formatter\ConsoleFormatter', 'arguments' => [['format' => "%%message%% %%context%%\n"]]],
    ], null, $commandWith(64)],
    'interactive_only' => [['handlers' => ['console' => ['type' => 'console', 'interactive_only' => true]]], [], null, $commandWith(64)],
    'nested_command' => [$console, [], null, [['command', 32], ['command', 256], $log('warning', 'Inner'), $log('info', 'Hidden'), ['terminate'], $log('warning', 'Outer'), ['terminate'], $log('error', 'After')]],
    'excluded_code' => [$codes([404, 405]), $line, '/', $failure(404)],
    'other_code' => [$codes([404, 405]), $line, '/', $failure(500)],
    'excluded_address' => [$codes([['400' => ['^/foo', '^/bar']]]), $line, '/foo', $failure(400)],
    'other_address' => [$codes([['400' => ['^/foo', '^/bar']]]), $line, '/other', $failure(400)],
    'no_exception' => [$codes([404]), $line, '/', [$log('info', 'Request'), $log('error', 'Failure')]],
    'no_request' => [$codes([404]), $line, null, $failure(404)],
];

$out = [];
foreach ($cases as $name => [$config, $services, $path, $steps]) {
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
    $container->setDefinition('event_dispatcher', (new Definition(EventDispatcher::class))->setPublic(true));
    $container->setDefinition('request_stack', (new Definition(RequestStack::class))->setPublic(true));
    $bundle = new MonologBundle();
    $container->registerExtension($bundle->getContainerExtension());
    $container->loadFromExtension('monolog', $replace($config));
    foreach ($services as $id => $service) {
        $container->setDefinition($id, new Definition($service['class'], $service['arguments'] ?? []));
    }
    $bundle->build($container);
    $container->addCompilerPass(new RegisterListenersPass());
    $container->setAlias('test.app', new Alias('monolog.logger', true));
    $container->compile();

    if (null !== $path) {
        $container->get('request_stack')->push(Request::create($path));
    }
    $outputs = $running = [];
    foreach ($steps as $step) {
        switch (array_shift($step)) {
            case 'command':
                $outputs[] = $running[] = $output = new BufferedOutput($step[0]);
                $container->get('event_dispatcher')->dispatch(new ConsoleCommandEvent(new Command('run'), new ArrayInput([]), $output), ConsoleEvents::COMMAND);
                break;
            case 'terminate':
                $container->get('event_dispatcher')->dispatch(new ConsoleTerminateEvent(new Command('run'), new ArrayInput([]), array_pop($running), 0), ConsoleEvents::TERMINATE);
                break;
            case 'log':
                if (isset($step[2]['status'])) {
                    $step[2] = ['exception' => new HttpException($step[2]['status'])];
                }
                $container->get('test.app')->log(...$step);
                break;
        }
    }
    $container->get('monolog.handler_lifecycle_manager')->close();

    $clean = static fn (string $text): string => preg_replace('/\d\d:\d\d:\d\d/', 'TIME', str_replace($dir, 'DIR', $text));
    $files = [];
    foreach (glob("$dir/*") as $file) {
        $files[basename($file)] = $clean(file_get_contents($file));
    }
    $out[$name] = [
        'config' => $config, 'services' => (object) $services, 'path' => $path, 'steps' => $steps,
        'outputs' => array_map(static fn (BufferedOutput $output): string => $clean($output->fetch()), $outputs),
        'files' => (object) $files,
    ];
}

echo json_encode($out, \JSON_PRETTY_PRINT | \JSON_UNESCAPED_SLASHES | \JSON_UNESCAPED_UNICODE | \JSON_THROW_ON_ERROR), "\n";
