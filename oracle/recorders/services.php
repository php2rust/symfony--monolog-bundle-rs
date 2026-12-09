<?php
// MonologBundle's service file (config/monolog.php at the pinned
// revision, from upstream/), loaded by a PhpFileLoader into an empty
// ContainerBuilder (scripts/record.sh services).
//
// Records the container after the load or the exception:
// - "definitions": every definition in order, with its class, parent,
//   flags, deprecation, factory, configurator, file, arguments, method
//   calls, properties, tags, decorated service, errors and changes;
// - "aliases": target, public flag and deprecation;
// - "parameters": every parameter.
// Values are typed as lib/dump.php writes them.
//
// Output: crates/monolog-bundle/tests/data/services.json

ini_set('display_errors', 'stderr');
error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
require '/oracle/vendor/autoload.php';
require __DIR__.'/lib/dump.php';

use Symfony\Component\Config\FileLocator;
use Symfony\Component\DependencyInjection\ContainerBuilder;
use Symfony\Component\DependencyInjection\Loader\PhpFileLoader;

$dir = '/work/upstream/symfony/monolog-bundle/config';

$out = [];
foreach (['monolog.php'] as $file) {
    $c = new ContainerBuilder();
    $loader = new PhpFileLoader($c, new FileLocator($dir));
    try {
        $loader->load($file);
    } catch (\Throwable $e) {
        $out[] = ['file' => $file, 'error' => [$e::class, $e->getMessage()]];
        continue;
    }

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

    $out[] = [
        'file' => $file,
        'definitions' => $definitions,
        'aliases' => $aliases,
        'parameters' => $parameters,
    ];
}

echo json_encode($out, \JSON_PRETTY_PRINT | \JSON_UNESCAPED_SLASHES | \JSON_UNESCAPED_UNICODE | \JSON_THROW_ON_ERROR), "\n";
