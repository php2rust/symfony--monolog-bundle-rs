//! `MonologBundle`'s service file (`config/monolog.php`): the file is
//! embedded under [`CONFIG_DIR`] (see [`symfony_finder::embedded`]) and
//! its Rust port is what the `PhpFileLoader` that loads it runs.
//!
//! Upstream: none

mod monolog;

use symfony_dependency_injection::loader::{ConfigCallable, PhpFile};
use symfony_finder::embedded;

/// `vendor/symfony/monolog-bundle/config`, relative to the embedded
/// vendor directory.
pub const CONFIG_DIR: &str = "symfony/monolog-bundle/config";

/// The service file, embedded, with its Rust port: the file's URL
/// (`vendor://symfony/monolog-bundle/config/monolog.php`) and the port,
/// for `PhpFileLoader::register()`.
pub fn php_files() -> Vec<(String, PhpFile)> {
    vec![(
        embedded::embed(&format!("{CONFIG_DIR}/monolog.php"), b""),
        PhpFile::callable(ConfigCallable::new(|arguments| {
            monolog::configure(&arguments.configurator)
        })),
    )]
}
