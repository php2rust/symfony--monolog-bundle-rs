<?php
// MonologBundle's Configuration tree on the oracle's Composer install
// (scripts/record.sh configuration).
//
// Records:
// - "versions": the installed versions of the packages the tree asks
//   Composer about (symfony/monolog-bridge);
// - "yaml" and "xml": YamlReferenceDumper's and XmlReferenceDumper's output
//   for the tree;
// - "cases": [name, configs, outcome, deprecations] where the outcome is
//   the processed configuration (lib/typed.php) or ["throws", class,
//   message];
// - "version_compare": [version1, version2, result] for PHP's
//   version_compare(), which the tree's interactive_only check uses.
//
// Output: crates/monolog-bundle/tests/data/configuration.json

ini_set('display_errors', 'stderr');
error_reporting(E_ALL);
require '/oracle/vendor/autoload.php';
require __DIR__.'/lib/typed.php';

use Composer\InstalledVersions;
use Symfony\Bundle\MonologBundle\DependencyInjection\Configuration;
use Symfony\Component\Config\Definition\Dumper\XmlReferenceDumper;
use Symfony\Component\Config\Definition\Dumper\YamlReferenceDumper;
use Symfony\Component\Config\Definition\Processor;

$stream = static fn (array $extra = []): array => ['handlers' => ['main' => ['type' => 'stream'] + $extra]];

$cases = [
    'empty' => [[]],
    'no configs' => [],
    'channels' => [['channels' => ['foo', 'bar']], ['channels' => ['baz']]],
    'channels unset' => [['channels' => ['foo']], ['channels' => false]],
    'timezone' => [['timezone' => 'UTC']],
    'timezone not a string' => [['timezone' => 12]],
    'use_microseconds' => [['use_microseconds' => false]],
    'debug handler name' => [['handlers' => ['debug' => ['type' => 'stream']]]],
    'type upper case' => [['handlers' => ['main' => ['type' => 'STREAM']]]],
    'type null' => [['handlers' => ['main' => ['type' => null]]]],
    'type missing' => [['handlers' => ['main' => ['path' => '/x']]]],
    'every default' => [$stream()],
    'unknown option' => [$stream(['nope' => 1])],
    'xml keys' => [['handler' => ['main' => ['type' => 'group', 'member' => ['a', 'b']]], 'channel' => ['x']]],
    'name attribute' => [['handlers' => [['name' => 'main', 'type' => 'stream']]]],
    'file_permission octal string' => [$stream(['file_permission' => '0644'])],
    'file_permission decimal string' => [$stream(['file_permission' => '644'])],
    'file_permission junk' => [$stream(['file_permission' => '0x9z'])],
    'file_permission int' => [$stream(['file_permission' => 0600])],
    'process_psr_3_messages scalar' => [$stream(['process_psr_3_messages' => 'yes'])],
    'process_psr_3_messages array' => [$stream(['process_psr_3_messages' => ['enabled' => true, 'date_format' => 'c', 'remove_used_context_fields' => false]])],
    'excluded_http_codes forms' => [['handlers' => [
        'main' => ['type' => 'fingers_crossed', 'handler' => 'n', 'excluded_http_codes' => [403, 404, [400 => ['^/foo', '^/bar']], ['code' => 405, 'urls' => ['^/x']], 'k' => 410, []]],
        'n' => ['type' => 'null'],
    ]]],
    'excluded_http_codes false' => [['handlers' => ['main' => ['type' => 'fingers_crossed', 'handler' => 'n', 'excluded_http_codes' => false], 'n' => ['type' => 'null']]]],
    'excluded_http_codes string' => [['handlers' => ['main' => ['type' => 'fingers_crossed', 'handler' => 'n', 'excluded_http_codes' => '404'], 'n' => ['type' => 'null']]]],
    'excluded_http_codes with strategy' => [['handlers' => ['main' => ['type' => 'fingers_crossed', 'handler' => 'n', 'excluded_http_codes' => [404], 'activation_strategy' => 's']]]],
    'excluded_http_codes on stream' => [$stream(['excluded_http_codes' => [404]])],
    'fingers_crossed without handler' => [['handlers' => ['main' => ['type' => 'fingers_crossed']]]],
    'sampling without handler' => [['handlers' => ['main' => ['type' => 'sampling']]]],
    'sampling factor 0' => [['handlers' => ['main' => ['type' => 'sampling', 'handler' => 'n', 'factor' => 0]]]],
    'filter accepted and min' => [['handlers' => ['main' => ['type' => 'filter', 'handler' => 'n', 'accepted_levels' => ['error'], 'min_level' => 'INFO']]]],
    'filter accepted and max' => [['handlers' => ['main' => ['type' => 'filter', 'handler' => 'n', 'accepted_levels' => ['error'], 'max_level' => 'ERROR']]]],
    'filter accepted' => [['handlers' => ['main' => ['type' => 'filter', 'handler' => 'n', 'accepted_level' => ['error', 'info']]]]],
    'service with formatter' => [['handlers' => ['main' => ['type' => 'service', 'id' => 'x', 'formatter' => 'f']]]],
    'service without id' => [['handlers' => ['main' => ['type' => 'service']]]],
    'rollbar both' => [['handlers' => ['main' => ['type' => 'rollbar', 'id' => 'x', 'token' => 't']]]],
    'rollbar none' => [['handlers' => ['main' => ['type' => 'rollbar']]]],
    'rollbar config' => [['handlers' => ['main' => ['type' => 'rollbar', 'token' => 't', 'config' => ['environment' => 'prod']]]]],
    'telegram missing channel' => [['handlers' => ['main' => ['type' => 'telegram', 'token' => 't']]]],
    'telegram topic string' => [['handlers' => ['main' => ['type' => 'telegram', 'token' => 't', 'channel' => 'c', 'topic' => '12']]]],
    'syslogudp without host' => [['handlers' => ['main' => ['type' => 'syslogudp']]]],
    'socket without connection' => [['handlers' => ['main' => ['type' => 'socket']]]],
    'pushover without user' => [['handlers' => ['main' => ['type' => 'pushover', 'token' => 't']]]],
    'pushover user int' => [['handlers' => ['main' => ['type' => 'pushover', 'token' => 't', 'user' => 5]]]],
    'pushover users' => [['handlers' => ['main' => ['type' => 'pushover', 'token' => 't', 'user' => ['a', 'b']]]]],
    'slack without token' => [['handlers' => ['main' => ['type' => 'slack', 'channel' => '#c']]]],
    'slackwebhook without url' => [['handlers' => ['main' => ['type' => 'slackwebhook']]]],
    'slack exclude_fields' => [['handlers' => ['main' => ['type' => 'slack', 'token' => 't', 'channel' => '#c', 'exclude_fields' => ['context']]]]],
    'cube without url' => [['handlers' => ['main' => ['type' => 'cube']]]],
    'amqp without exchange' => [['handlers' => ['main' => ['type' => 'amqp']]]],
    'loggly without token' => [['handlers' => ['main' => ['type' => 'loggly']]]],
    'loggly tags string' => [['handlers' => ['main' => ['type' => 'loggly', 'token' => 't', 'tags' => ' a, b ,,c-d.e_f, 0 ']]]],
    'loggly tags array' => [['handlers' => ['main' => ['type' => 'loggly', 'token' => 't', 'tags' => ['x' => ' a ', '', 'b', 5, true]]]]],
    'loggly invalid tags' => [['handlers' => ['main' => ['type' => 'loggly', 'token' => 't', 'tags' => ['ok', '-bad', 'b@d', "nl\n"]]]]],
    'loggly tag xml' => [['handlers' => ['main' => ['type' => 'loggly', 'token' => 't', 'tag' => ['a', 'b']]]]],
    'logentries without token' => [['handlers' => ['main' => ['type' => 'logentries']]]],
    'insightops without token' => [['handlers' => ['main' => ['type' => 'insightops']]]],
    'flowdock without token' => [['handlers' => ['main' => ['type' => 'flowdock']]]],
    'flowdock without from_email' => [['handlers' => ['main' => ['type' => 'flowdock', 'token' => 't']]]],
    'flowdock without source' => [['handlers' => ['main' => ['type' => 'flowdock', 'token' => 't', 'from_email' => 'a@b']]]],
    'server_log without host' => [['handlers' => ['main' => ['type' => 'server_log']]]],
    'interactive_only' => [$stream(['interactive_only' => true])],
    'console_formatter_options not array' => [['handlers' => ['main' => ['type' => 'console', 'console_formatter_options' => 'x']]]],
    'console_formatter_options' => [['handlers' => ['main' => ['type' => 'console', 'console_formatter_options' => ['format' => '%message%']]]]],
    'gelf publisher string' => [['handlers' => ['main' => ['type' => 'gelf', 'publisher' => 'p']]]],
    'gelf publisher hostname' => [['handlers' => ['main' => ['type' => 'gelf', 'publisher' => ['hostname' => 'h', 'encoder' => 'json']]]]],
    'gelf publisher empty' => [['handlers' => ['main' => ['type' => 'gelf', 'publisher' => []]]]],
    'gelf bad encoder' => [['handlers' => ['main' => ['type' => 'gelf', 'publisher' => ['hostname' => 'h', 'encoder' => 'xml']]]]],
    'gelf without publisher' => [['handlers' => ['main' => ['type' => 'gelf']]]],
    'mongodb string' => [['handlers' => ['main' => ['type' => 'mongodb', 'mongodb' => 'client']]]],
    'mongodb uri' => [['handlers' => ['main' => ['type' => 'mongodb', 'mongodb' => ['uri' => 'mongodb://h', 'username' => 'u', 'password' => 'p']]]]],
    'mongodb empty' => [['handlers' => ['main' => ['type' => 'mongodb', 'mongodb' => []]]]],
    'mongodb missing' => [['handlers' => ['main' => ['type' => 'mongodb']]]],
    'elasticsearch string' => [['handlers' => ['main' => ['type' => 'elastic_search', 'elasticsearch' => 'client']]]],
    'elasticsearch hosts' => [['handlers' => ['main' => ['type' => 'elastic_search', 'elasticsearch' => ['hosts' => ['http://a:9200']]]]]],
    'elasticsearch empty' => [['handlers' => ['main' => ['type' => 'elastica', 'elasticsearch' => []]]]],
    'redis string' => [['handlers' => ['main' => ['type' => 'redis', 'redis' => 'client']]]],
    'redis missing' => [['handlers' => ['main' => ['type' => 'redis']]]],
    'redis empty' => [['handlers' => ['main' => ['type' => 'redis', 'redis' => []]]]],
    'predis deprecated' => [['handlers' => ['main' => ['type' => 'predis', 'predis' => 'client', 'redis' => 'client']]]],
    'predis missing redis' => [['handlers' => ['main' => ['type' => 'predis', 'predis' => ['host' => 'h']]]]],
    'native_mailer' => [['handlers' => ['main' => ['type' => 'native_mailer', 'from_email' => 'a@b', 'to_email' => 'c@d', 'subject' => 's', 'header' => ['X: y'], 'parameter' => ['-f a@b']]]]],
    'native_mailer missing subject' => [['handlers' => ['main' => ['type' => 'native_mailer', 'from_email' => 'a@b', 'to_email' => ['c@d']]]]],
    'native_mailer parameter with CR' => [['handlers' => ['main' => ['type' => 'native_mailer', 'from_email' => 'a@b', 'to_email' => 'c@d', 'subject' => 's', 'parameters' => ["a\rb"]]]]],
    'symfony_mailer prototype' => [['handlers' => ['main' => ['type' => 'symfony_mailer', 'email_prototype' => 'proto']]]],
    'symfony_mailer prototype method' => [['handlers' => ['main' => ['type' => 'symfony_mailer', 'email_prototype' => ['id' => 'proto', 'method' => 'create'], 'mailer' => 'm', 'content_type' => 'text/html']]]],
    'symfony_mailer missing' => [['handlers' => ['main' => ['type' => 'symfony_mailer', 'from_email' => 'a@b']]]],
    'symfony_mailer prototype without id' => [['handlers' => ['main' => ['type' => 'symfony_mailer', 'email_prototype' => ['method' => 'x']]]]],
    'verbosity defaults' => [['handlers' => ['main' => ['type' => 'console']]]],
    'verbosity bad name' => [['handlers' => ['main' => ['type' => 'console', 'verbosity_levels' => ['VERBOSITY_LOUD' => 'INFO']]]]],
    'verbosity silent' => [['handlers' => ['main' => ['type' => 'console', 'verbosity_levels' => ['verbosity_silent' => 'INFO']]]]],
    'verbosity bad level' => [['handlers' => ['main' => ['type' => 'console', 'verbosity_levels' => ['VERBOSITY_NORMAL' => 'LOUD']]]]],
    'verbosity bad level int' => [['handlers' => ['main' => ['type' => 'console', 'verbosity_levels' => ['VERBOSITY_NORMAL' => 7]]]]],
    'verbosity null level' => [['handlers' => ['main' => ['type' => 'console', 'verbosity_levels' => ['VERBOSITY_NORMAL' => null]]]]],
    'verbosity float level' => [['handlers' => ['main' => ['type' => 'console', 'verbosity_levels' => ['VERBOSITY_NORMAL' => 300.0]]]]],
    'verbosity bool level' => [['handlers' => ['main' => ['type' => 'console', 'verbosity_levels' => ['VERBOSITY_NORMAL' => true]]]]],
    'verbosity numeric string level' => [['handlers' => ['main' => ['type' => 'console', 'verbosity_levels' => ['VERBOSITY_NORMAL' => '250']]]]],
    'verbosity int key 7' => [['handlers' => ['main' => ['type' => 'console', 'verbosity_levels' => [7 => 'INFO']]]]],
    'verbosity not array' => [['handlers' => ['main' => ['type' => 'console', 'verbosity_levels' => 'INFO']]]],
    'channels string' => [$stream(['channels' => 'foo'])],
    'channels exclusive string' => [$stream(['channels' => '!foo'])],
    'channels list' => [$stream(['channels' => ['a', 'b', 'a']])],
    'channels mixed' => [$stream(['channels' => ['!a', 'b']])],
    'channels mixed after inclusive' => [$stream(['channels' => ['a', '!b']])],
    'channels type and elements' => [$stream(['channels' => ['type' => 'exclusive', 'elements' => ['a', 'b']]])],
    'channels type conflicts' => [$stream(['channels' => ['type' => 'inclusive', 'elements' => ['!a']]])],
    'channels bad type' => [$stream(['channels' => ['type' => 'other', 'elements' => ['a']]])],
    'channels empty list' => [$stream(['channels' => []])],
    'channels empty elements' => [$stream(['channels' => ['type' => 'inclusive', 'elements' => []]])],
    'channels type only' => [$stream(['channels' => ['type' => 'exclusive']])],
    'channels null' => [$stream(['channels' => null])],
    'channels xml' => [$stream(['channels' => ['type' => 'exclusive', 'channel' => ['a', 'b']]])],
    'channels int elements' => [$stream(['channels' => [1, '1', 2]])],
    'channels merged' => [$stream(['channels' => ['a']]), $stream(['channels' => ['b']])],
    'channels merged dedup' => [$stream(['channels' => ['a']]), $stream(['channels' => ['a']])],
    'channels merged conflict' => [$stream(['channels' => 'A']), ['handlers' => ['main' => ['channels' => '!B']]]],
    'members no deep merging' => [['handlers' => ['g' => ['type' => 'group', 'members' => ['a', 'b']]]], ['handlers' => ['g' => ['members' => ['c']]]]],
    'handlers unset' => [['handlers' => ['main' => ['type' => 'stream']]], ['handlers' => false]],
    'handler unset' => [['handlers' => ['main' => ['type' => 'stream'], 'other' => ['type' => 'null']]], ['handlers' => ['main' => false]]],
    'nested and priority' => [['handlers' => ['main' => ['type' => 'stream', 'nested' => true, 'priority' => 10, 'enabled' => false]]]],
];

$processor = new Processor();
$configuration = new Configuration();

$deprecations = [];
set_error_handler(static function (int $type, string $message) use (&$deprecations) {
    if (\E_USER_DEPRECATED === $type || \E_DEPRECATED === $type) {
        $deprecations[] = $message;

        return true;
    }

    return false;
});

$recorded = [];
foreach ($cases as $name => $configs) {
    $deprecations = [];
    $outcome = typed_call(static fn () => $processor->processConfiguration($configuration, $configs));
    $recorded[] = [$name, typed_value($configs), $outcome, $deprecations];
}
restore_error_handler();

$versions = [
    '7.4.0', '7.4.0.0', '8.1.6.0', '7.3.9.0', '7.4.0.0-RC1', '7.4.0-beta2', '7.4', '7.4.0.1',
    '7.4.x-dev', 'dev-main', '9999999-dev', '7.4.0-dev', '7.4.0-alpha1', '7.4.0-a1', '7.4.0-pl1',
    '7.4.0-p1', '7.4.0rc1', '7.4.0RC1', '7.4.0#1', '#7', '', '1.0.0+build', '1..0', '1.0.', 'x',
    '1.0a', '1.0-foo', '1_0', '7.10', '7.9', '007.4', '1.0.0-dev', '1.0.0-patch1',
    '.', '..', '-1', '1-', '1.0-', '.1', 'a.', '1.a.', '1.0..', '1-.', '#1.', '1.0_', '1.0.dev',
    '1.', '1.0.1', 'beta', 'b1', 'RC', 'Rc1', 'p', 'pl2', '1.0.0.0.0', '99999999999999999999',
];
$compared = [];
foreach ($versions as $a) {
    foreach (['7.4.0', '7.4.0.0', '1.0', '1.0.0-dev', 'dev', '', '1', '.', 'a', '#', '1.0.', 'rc'] as $b) {
        $compared[] = [$a, $b, version_compare($a, $b)];
    }
}

echo json_encode([
    'versions' => ['symfony/monolog-bridge' => InstalledVersions::getVersion('symfony/monolog-bridge')],
    'yaml' => base64_encode((new YamlReferenceDumper())->dump($configuration)),
    'xml' => base64_encode((new XmlReferenceDumper())->dump($configuration)),
    'cases' => $recorded,
    'version_compare' => $compared,
], \JSON_PRETTY_PRINT | \JSON_UNESCAPED_SLASHES), "\n";
