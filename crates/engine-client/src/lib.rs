//! Starts and supervises run hosts.

#![forbid(unsafe_code)]

mod config;
mod error;
mod host;
mod supervisor;

#[cfg(test)]
mod host_tests;

pub use config::{
    DEFAULT_EVENT_CAPACITY, DEFAULT_EXIT_GRACE_PERIOD, DEFAULT_STOP_TIMEOUT, DEFAULT_WRITE_TIMEOUT,
    LaunchConfig, SANDBOX_EXEC_PATH, SANDBOX_PROFILE, build_command,
};
pub use error::ClientError;
pub use host::{RunEnd, RunEvent, RunHost};
