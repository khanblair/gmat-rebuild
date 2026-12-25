//! Starts and supervises run hosts.

#![forbid(unsafe_code)]

mod check;
mod config;
mod describe;
mod error;
mod host;
mod keep_alive;
mod sequence;
mod summary;
mod supervisor;

#[cfg(test)]
mod check_tests;
#[cfg(test)]
mod describe_tests;
#[cfg(test)]
mod host_tests;
#[cfg(test)]
mod keep_alive_tests;
#[cfg(test)]
mod sequence_tests;
#[cfg(test)]
mod solver_progress_tests;
#[cfg(test)]
mod summary_tests;

pub use check::{CheckError, pre_run_check};
pub use config::{
    DEFAULT_EVENT_CAPACITY, DEFAULT_EXIT_GRACE_PERIOD, DEFAULT_STOP_TIMEOUT, DEFAULT_WRITE_TIMEOUT,
    LaunchConfig, PLUGINS_OFF_ENV, SANDBOX_EXEC_PATH, SANDBOX_PROFILE, build_command, plugins_off,
    set_plugins_off,
};
pub use describe::{DescribeError, DescribeReport, describe};
pub use error::ClientError;
pub use host::{RunEnd, RunEvent, RunHost};
pub use sequence::{SequenceError, SequenceNode, SequenceReport, read_sequence};
pub use summary::{CommandSummaries, SummaryError, request_command_summaries};
