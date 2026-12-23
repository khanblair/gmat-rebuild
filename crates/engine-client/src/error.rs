//! Error types returned by `engine-client`.

use std::io;
use std::path::PathBuf;

use engine_protocol::ProtocolError;
use thiserror::Error;

/// Errors produced when configuring, launching or controlling a run host.
#[derive(Debug, Error)]
pub enum ClientError {
    #[error("path has no parent directory: {0}")]
    MissingParentDir(PathBuf),

    #[error("failed to resolve path {path}: {source}")]
    CanonicalizePath {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("mission script {script} resolves to {resolved}, outside its folder {expected_dir}")]
    MissionScriptOutsideFolder {
        script: PathBuf,
        resolved: PathBuf,
        expected_dir: PathBuf,
    },

    #[error("failed to prepare run directory {path}: {source}")]
    RunDir {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("failed to open host output log {path}: {source}")]
    OutputLog {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("failed to create socket pair: {0}")]
    SocketPair(#[source] io::Error),

    #[error("failed to start host process: {0}")]
    Spawn(#[source] io::Error),

    #[error("run host needs the sandbox, but the launch config turns it off")]
    SandboxDisabled,

    #[error("host has already ended")]
    HostEnded,

    #[error("failed to send control action: {0}")]
    SendFailed(#[source] io::Error),

    #[error(transparent)]
    Protocol(#[from] ProtocolError),
}
