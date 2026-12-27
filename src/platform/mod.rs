//! Integration with the operating system.

mod commands;
mod instance;

pub use commands::{command_exists, is_elevated, open_target, run_command, run_elevated_ps};
pub use instance::acquire_instance_lock;
