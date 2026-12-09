//! `MonologBundle`'s compiler passes (`DependencyInjection/Compiler/`).
//!
//! Upstream: none

mod add_handlers_to_manager_pass;
mod add_processors_pass;
mod logger_channel_pass;

pub use add_handlers_to_manager_pass::AddHandlersToManagerPass;
pub use add_processors_pass::AddProcessorsPass;
pub use logger_channel_pass::LoggerChannelPass;
