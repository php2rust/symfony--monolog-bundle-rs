//! Port of Symfony\Bundle\MonologBundle\MonologBundle.php: the bundle,
//! which registers the compiler passes and the `monolog` extension, and
//! closes the handlers on shutdown.
//!
//! PHP's `Bundle::createContainerExtension()` finds
//! `Symfony\Bundle\MonologBundle\DependencyInjection\MonologExtension`
//! by name; here [`MonologBundle`] returns it. The lifecycle manager is
//! whatever object the container gives: `close()` is a method call on it.
//!
//! Symfony source copyright (c) Fabien Potencier; distributed under MIT.
//!
//! Upstream: symfony/monolog-bundle src/MonologBundle.php

#![expect(
    clippy::disallowed_types,
    reason = "a bundle's extension is shared as an Arc, as http-kernel's Bundle holds it"
)]

use std::sync::Arc;

use symfony_dependency_injection::InvalidBehavior;
use symfony_dependency_injection::compiler::{Pass, PassType};
use symfony_dependency_injection::container_builder::ContainerBuilder;
use symfony_dependency_injection::exception::{Error, ErrorKind, Result};
use symfony_dependency_injection::extension::ExtensionInterface;
use symfony_http_kernel::bundle::{Bundle, BundleSubclass};

use crate::dependency_injection::MonologExtension;
use crate::dependency_injection::compiler::{
    AddHandlersToManagerPass, AddProcessorsPass, LoggerChannelPass,
};
use crate::object::call;

/// `final class MonologBundle extends Bundle`.
#[derive(Debug, Default, Clone, Copy)]
pub struct MonologBundle;

impl MonologBundle {
    /// `MonologBundle::class`.
    pub const CLASS: &'static str = "Symfony\\Bundle\\MonologBundle\\MonologBundle";

    /// `new MonologBundle()`.
    pub fn new() -> Bundle<Self> {
        Bundle::new(Self::CLASS, Self)
    }
}

impl BundleSubclass for MonologBundle {
    fn file_name(&self) -> String {
        "vendor://symfony/monolog-bundle/src/MonologBundle.php".to_owned()
    }

    fn build(bundle: &Bundle<Self>, container: &mut ContainerBuilder) -> Result<()> {
        // parent::build($container) does nothing.
        let _ = bundle;

        container.add_compiler_pass(
            Pass::new(LoggerChannelPass::new()),
            PassType::BeforeOptimization,
            0,
        )?;
        container.add_compiler_pass(
            Pass::new(AddProcessorsPass::new()),
            PassType::BeforeOptimization,
            0,
        )?;
        container.add_compiler_pass(
            Pass::new(AddHandlersToManagerPass::new()),
            PassType::BeforeOptimization,
            0,
        )?;
        Ok(())
    }

    fn shutdown(bundle: &Bundle<Self>) -> Result<()> {
        // parent::shutdown() does nothing.
        let Some(container) = bundle.container() else {
            return Ok(());
        };
        if container.has("monolog.handler_lifecycle_manager") {
            let manager = container
                .get(
                    "monolog.handler_lifecycle_manager",
                    InvalidBehavior::Exception,
                )?
                .unwrap_or_default();
            call(&manager, "close", &[]).map_err(|e| {
                Error::new(
                    ErrorKind::Other(e.class.clone()),
                    e.message.to_string_lossy().into_owned(),
                )
                .with_code(e.code)
            })?;
        }
        Ok(())
    }

    fn create_container_extension(
        _bundle: &Bundle<Self>,
    ) -> Result<Option<Arc<dyn ExtensionInterface>>> {
        Ok(Some(Arc::new(MonologExtension::new())))
    }
}
