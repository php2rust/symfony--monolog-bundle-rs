//! Port of Symfony\Bundle\MonologBundle\HandlerLifecycleManager: closes
//! the registered handlers when the kernel shuts down.
//!
//! The handlers are injected as an iterator of weak references, so only
//! handlers that have already been instantiated are closed. Unused
//! handlers are not instantiated just to be closed. A handler is whatever
//! object the container gives; `close()` is a method call on it.
//!
//! Symfony source copyright (c) Fabien Potencier; distributed under MIT.
//!
//! Upstream: symfony/monolog-bundle src/HandlerLifecycleManager.php

use php2rs_compatibility_tools::value::value::{PhpObject, Thrown};
use php2rs_compatibility_tools::value::{PhpArray, Value};

use crate::object::{call, values};

/// `HandlerLifecycleManager::class`.
pub const HANDLER_LIFECYCLE_MANAGER: &str =
    "Symfony\\Bundle\\MonologBundle\\HandlerLifecycleManager";

/// `class HandlerLifecycleManager`.
#[derive(Debug)]
pub struct HandlerLifecycleManager {
    /// `iterable<HandlerInterface>`.
    handlers: Value,
}

impl HandlerLifecycleManager {
    /// `new HandlerLifecycleManager($handlers)`.
    pub const fn new(handlers: Value) -> Self {
        Self { handlers }
    }

    /// `close()`.
    pub fn close(&self) -> Result<(), Thrown> {
        for handler in values(&self.handlers)? {
            call(&handler, "close", &[])?;
        }
        Ok(())
    }
}

impl PhpObject for HandlerLifecycleManager {
    fn class(&self) -> &str {
        HANDLER_LIFECYCLE_MANAGER
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        class
            .trim_start_matches('\\')
            .eq_ignore_ascii_case(HANDLER_LIFECYCLE_MANAGER)
    }

    fn methods(&self) -> Vec<String> {
        vec!["__construct".to_owned(), "close".to_owned()]
    }

    fn call_method(&self, name: &str, _arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        name.eq_ignore_ascii_case("close")
            .then(|| self.close().map(|()| Value::Null))
    }
}
