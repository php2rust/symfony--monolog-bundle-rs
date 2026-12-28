//! Port of Symfony\Bundle\MonologBundle\DependencyInjection\Compiler\AddHandlersToManagerPass:
//! injects every `monolog.handler` service into the handler lifecycle
//! manager as an iterator of references that ignore uninitialized
//! services, so that only handlers already made are closed on kernel
//! shutdown.
//!
//! Symfony source copyright (c) Fabien Potencier; distributed under MIT.
//!
//! Upstream: symfony/monolog-bundle src/DependencyInjection/Compiler/AddHandlersToManagerPass.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_dependency_injection::argument::IteratorArgument;
use symfony_dependency_injection::compiler::{
    CompilerPassInterface, find_and_sort_tagged_services,
};
use symfony_dependency_injection::{ContainerBuilder, InvalidBehavior, Reference, Result};

/// `class AddHandlersToManagerPass implements CompilerPassInterface`.
#[derive(Debug, Clone, Default)]
pub struct AddHandlersToManagerPass;

impl AddHandlersToManagerPass {
    /// `AddHandlersToManagerPass::class`.
    pub const CLASS: &'static str =
        "Symfony\\Bundle\\MonologBundle\\DependencyInjection\\Compiler\\AddHandlersToManagerPass";

    /// `new AddHandlersToManagerPass()`.
    pub const fn new() -> Self {
        Self
    }
}

impl CompilerPassInterface for AddHandlersToManagerPass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        let tagged_iterator_argument =
            IteratorArgument::tagged("monolog.handler", None, false, Vec::new(), true);
        let references = find_and_sort_tagged_services(tagged_iterator_argument, container, &[])?;

        // Weak references skip handlers that have not been instantiated
        // yet, so unused handlers are not instantiated (and do not open
        // resources) just to be closed.
        let mut weak = PhpArray::new();
        for (key, reference) in references.iter() {
            let id = Reference::from_value(reference).map_or_else(
                || {
                    String::from_utf8_lossy(&reference.to_php_string().unwrap_or_default())
                        .into_owned()
                },
                |r| r.id().to_owned(),
            );
            weak.insert(
                key.clone(),
                Value::from(Reference::with_behavior(
                    id,
                    InvalidBehavior::IgnoreUninitialized,
                )),
            );
        }

        container
            .get_definition("monolog.handler_lifecycle_manager")?
            .set_argument(0, IteratorArgument::new(weak).to_value());
        Ok(())
    }
}
