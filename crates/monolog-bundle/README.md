# Symfony MonologBundle

Private workspace crate: a port of `symfony/monolog-bundle` v4.1.0 (`a22de65d`), as installed by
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
`tests/data/configuration.json`).

| Contract | Source | Evidence |
|---|---|---|
| The `monolog` tree: `use_microseconds`, `timezone`, `channels` and every handler option with upstream's defaults, normalizations (type, `file_permission`, `excluded_http_codes`, `process_psr_3_messages`, Loggly `tags`, `to_email`, the `publisher`/`mongodb`/`elasticsearch`/`redis`/`predis`/`email_prototype` service shorthands, `verbosity_levels`, inclusive/exclusive `channels`), XML plural names, validation rules and messages, the deprecated `predis` option; `YamlReferenceDumper`'s and `XmlReferenceDumper`'s reference of it; `version_compare()` for the `interactive_only` check | `src/DependencyInjection/Configuration.php` | ConfigurationTest (19 of 19); 119 recorded cases, both reference dumps, 948 recorded `version_compare()` results |
