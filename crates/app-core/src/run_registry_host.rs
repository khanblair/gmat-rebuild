//! Launcher and host control types used by the run registry.

use std::time::Duration;

use engine_client::{ClientError, CommandSummaries, LaunchConfig, RunEvent, RunHost, SummaryError};
use engine_protocol::CommandSummaryRequest;
use futures::channel::mpsc::Receiver;
use thiserror::Error;

/// Errors from a launcher or a host control action.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RunLaunchError {
    #[error("{0}")]
    Message(String),
}

impl From<ClientError> for RunLaunchError {
    fn from(error: ClientError) -> Self {
        Self::Message(error.to_string())
    }
}

/// The controls a registry needs from one launched host.
pub trait RunControl: Send + Sync {
    fn start(&self) -> Result<(), RunLaunchError>;
    fn stop(&self) -> Result<(), RunLaunchError>;

    /// Asks the host to pause the run. The default refuses, so a control without pause needs no change.
    fn pause(&self) -> Result<(), RunLaunchError> {
        Err(RunLaunchError::Message(
            "this run host does not support pause".to_owned(),
        ))
    }

    /// Asks the host to resume a paused run. The default refuses, as `pause` does.
    fn resume(&self) -> Result<(), RunLaunchError> {
        Err(RunLaunchError::Message(
            "this run host does not support resume".to_owned(),
        ))
    }

    /// Asks the host for the command summaries of its finished run. Only a host kept open
    /// after `end` answers; the default refuses, so a control without one needs no change.
    fn command_summaries(
        &self,
        _request: &CommandSummaryRequest,
        _timeout: Duration,
    ) -> Result<CommandSummaries, SummaryError> {
        Err(SummaryError::HostFailed {
            reason: "this run host does not keep command summaries".to_owned(),
        })
    }
}

/// A host handle and its event stream returned by a launcher.
pub struct LaunchedRun {
    pub control: Box<dyn RunControl>,
    pub events: Receiver<RunEvent>,
}

/// Creates one host for a run. Tests can provide a fake implementation.
pub trait RunLauncher: Send + Sync {
    fn launch(&self, config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError>;
}

/// The production launcher backed by [`RunHost`].
#[derive(Debug, Default, Clone, Copy)]
pub struct EngineRunLauncher;

struct EngineRunControl(RunHost);

impl RunControl for EngineRunControl {
    fn start(&self) -> Result<(), RunLaunchError> {
        self.0.run().map_err(RunLaunchError::from)
    }

    fn stop(&self) -> Result<(), RunLaunchError> {
        self.0.stop().map_err(RunLaunchError::from)
    }

    fn pause(&self) -> Result<(), RunLaunchError> {
        self.0.pause().map_err(RunLaunchError::from)
    }

    fn resume(&self) -> Result<(), RunLaunchError> {
        self.0.resume().map_err(RunLaunchError::from)
    }

    fn command_summaries(
        &self,
        request: &CommandSummaryRequest,
        timeout: Duration,
    ) -> Result<CommandSummaries, SummaryError> {
        self.0.command_summaries(request, timeout)
    }
}

impl RunLauncher for EngineRunLauncher {
    fn launch(&self, config: LaunchConfig) -> Result<LaunchedRun, RunLaunchError> {
        let (host, events) = RunHost::spawn(&config).map_err(RunLaunchError::from)?;
        Ok(LaunchedRun {
            control: Box::new(EngineRunControl(host)),
            events,
        })
    }
}
