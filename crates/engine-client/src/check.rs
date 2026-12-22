//! Pre-run check: asks a sandboxed host to inventory a mission without running it.
//!
//! The check uses its own reader thread and does not produce `RunEvent`s, so
//! run behaviour is unchanged. Every outcome other than a `check-result`
//! followed by `end` (status `completed`) is an error, never an empty report.

use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use engine_protocol::{
    CheckResultFrame, ControlAction, EndStatus, HostFrame, ProtocolError, decode_frame,
    write_action,
};
use thiserror::Error;

use crate::config::{LaunchConfig, command_for_paths, resolve_paths};
use crate::error::ClientError;
use crate::host::{SuperviseConfig, open_output_log};
use crate::supervisor::{ChildGuard, Supervisor, map_send_error};

/// Why a pre-run check did not produce a report.
#[derive(Debug, Error)]
pub enum CheckError {
    #[error("pre-run check needs the sandbox, but the launch config turns it off")]
    SandboxDisabled,

    #[error(transparent)]
    Launch(ClientError),

    #[error("mission did not load: {message}")]
    LoadError { message: String, lines: Vec<u32> },

    #[error("pre-run check did not finish within {limit:?}; the host was killed")]
    TimedOut { limit: Duration },

    #[error("host failed during the pre-run check: {reason}")]
    HostFailed { reason: String },
}

/// One item from the reader thread: a decoded frame, a clean close, or a read error.
pub(crate) type ReaderItem = Result<Option<HostFrame>, ProtocolError>;

/// Starts a sandboxed host, asks it for a pre-run check and returns the report.
///
/// `config.run_dir` is the caller's existing temporary output folder. No run
/// folder is created, and the mission's commands and output files are not run
/// or written. `time_limit` covers the whole call, including host start-up. If
/// it passes, the host is killed and reaped before the error is returned.
pub fn pre_run_check(
    config: &LaunchConfig,
    time_limit: Duration,
) -> Result<CheckResultFrame, CheckError> {
    let deadline = Instant::now() + time_limit;
    if !config.sandbox {
        return Err(CheckError::SandboxDisabled);
    }
    let paths = resolve_paths(config).map_err(CheckError::Launch)?;
    let mut command = command_for_paths(&paths, config.sandbox);
    let (log_out, log_err) = open_output_log(&paths.run_dir).map_err(CheckError::Launch)?;
    let (parent_end, child_end) =
        UnixStream::pair().map_err(|source| CheckError::Launch(ClientError::SocketPair(source)))?;
    command
        .stdin(Stdio::from(OwnedFd::from(child_end)))
        .stdout(Stdio::from(log_out))
        .stderr(Stdio::from(log_err));

    let child = command
        .spawn()
        .map_err(|source| CheckError::Launch(ClientError::Spawn(source)))?;
    supervise_check(
        parent_end,
        Some(child),
        SuperviseConfig::from(config),
        time_limit,
        deadline,
    )
}

/// Sends `check` on an already connected stream and waits for the report.
///
/// `child` is killed and reaped on every error path that leaves it running.
pub(crate) fn supervise_check(
    mut stream: UnixStream,
    child: Option<Child>,
    cfg: SuperviseConfig,
    time_limit: Duration,
    deadline: Instant,
) -> Result<CheckResultFrame, CheckError> {
    // ChildGuard kills and reaps the child on any error before supervision starts.
    let mut child_guard = ChildGuard::new(child);
    stream
        .set_write_timeout(Some(cfg.write_timeout))
        .map_err(|source| CheckError::Launch(ClientError::SocketPair(source)))?;
    write_action(&mut stream, ControlAction::Check)
        .map_err(|err| CheckError::Launch(map_send_error(err, false)))?;
    let reader_stream = stream
        .try_clone()
        .map_err(|source| CheckError::Launch(ClientError::SocketPair(source)))?;

    let supervisor = Supervisor::new(
        child_guard.take(),
        stream,
        cfg.stop_timeout,
        cfg.exit_grace_period,
    );
    let (tx, rx) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("engine-check-reader".to_owned())
        .spawn(move || read_frames(reader_stream, tx));
    if let Err(source) = spawned {
        supervisor.close_connection();
        supervisor.kill_and_reap_child();
        return Err(CheckError::Launch(ClientError::Spawn(source)));
    }
    await_report(&rx, &supervisor, deadline, time_limit)
}

pub(crate) fn read_frames(mut reader: UnixStream, tx: Sender<ReaderItem>) {
    loop {
        match decode_frame(&mut reader) {
            Ok(Some(frame)) => {
                let is_end = matches!(frame, HostFrame::End(_));
                if tx.send(Ok(Some(frame))).is_err() || is_end {
                    return;
                }
            }
            other => {
                let _ = tx.send(other);
                return;
            }
        }
    }
}

fn await_report(
    rx: &Receiver<ReaderItem>,
    supervisor: &Arc<Supervisor>,
    deadline: Instant,
    time_limit: Duration,
) -> Result<CheckResultFrame, CheckError> {
    let mut report: Option<CheckResultFrame> = None;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let item = match rx.recv_timeout(remaining) {
            Ok(item) => item,
            Err(RecvTimeoutError::Timeout) => {
                supervisor.mark_ended();
                supervisor.close_connection();
                supervisor.kill_and_reap_child();
                return Err(CheckError::TimedOut { limit: time_limit });
            }
            Err(RecvTimeoutError::Disconnected) => Ok(None),
        };
        if let Some(outcome) = handle_item(item, &mut report, supervisor) {
            return outcome;
        }
    }
}

/// Handles one reader item. `None` means keep waiting; `Some` is the final outcome.
fn handle_item(
    item: ReaderItem,
    report: &mut Option<CheckResultFrame>,
    supervisor: &Arc<Supervisor>,
) -> Option<Result<CheckResultFrame, CheckError>> {
    match item {
        // The host sends run-state frames (for example `loading`) while it prepares the check.
        Ok(Some(HostFrame::Ready(_) | HostFrame::Log(_) | HostFrame::RunState(_))) => None,
        Ok(Some(HostFrame::CheckResult(frame))) => {
            if report.is_some() {
                finish_detached(supervisor);
                return Some(Err(host_failed("host sent check-result twice")));
            }
            *report = Some(frame);
            None
        }
        Ok(Some(HostFrame::LoadError(frame))) => {
            finish_detached(supervisor);
            Some(Err(CheckError::LoadError {
                message: frame.message,
                lines: frame.lines,
            }))
        }
        Ok(Some(HostFrame::End(end))) => {
            finish_detached(supervisor);
            Some(match (end.status, report.take()) {
                (EndStatus::Completed, Some(frame)) => Ok(frame),
                (EndStatus::Completed, None) => {
                    Err(host_failed("host sent end before check-result"))
                }
                (status, _) => Err(host_failed(format!(
                    "host ended the check with status {status:?}"
                ))),
            })
        }
        Ok(Some(other)) => {
            finish_detached(supervisor);
            Some(Err(host_failed(format!(
                "unexpected frame type {} during pre-run check",
                other.frame_type()
            ))))
        }
        Ok(None) => Some(Err(host_gone(
            supervisor,
            "host closed the socket before sending end",
        ))),
        Err(err) => {
            supervisor.mark_ended();
            supervisor.close_connection();
            supervisor.kill_and_reap_child();
            Some(Err(host_failed(format!("bad frame from host: {err}"))))
        }
    }
}

/// Records the host's exit reason, then closes the socket and reaps the child in the background.
pub(crate) fn host_gone(supervisor: &Arc<Supervisor>, fallback: &str) -> CheckError {
    let reason = supervisor.disconnect_reason(fallback);
    finish_detached(supervisor);
    host_failed(reason)
}

/// Ends supervision after a complete exchange or a deliberate early return.
pub(crate) fn finish_detached(supervisor: &Arc<Supervisor>) {
    supervisor.mark_ended();
    supervisor.close_connection();
    Supervisor::spawn_graceful_reaper(supervisor);
}

pub(crate) fn host_failed(reason: impl Into<String>) -> CheckError {
    CheckError::HostFailed {
        reason: reason.into(),
    }
}
