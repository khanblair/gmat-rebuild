//! Launcher and host control types used by the run registry.

use engine_client::{ClientError, LaunchConfig, RunEvent, RunHost};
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
