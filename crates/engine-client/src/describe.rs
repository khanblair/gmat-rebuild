//! Describe probe: asks a sandboxed host for the engine's creatable resource types, fields and commands.
//!
//! Like the pre-run check, no mission runs and no run folder is created. The
//! host answers in parts, which this module joins into one report.

use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use engine_protocol::{
    CommandsFrame, ControlAction, DescribeFrame, DescribeSummaryFrame, EndStatus, HostFrame,
    ResourceTypeFrame, write_action,
};
use thiserror::Error;

use crate::check::{ReaderItem, finish_detached, read_frames};
use crate::config::{LaunchConfig, command_for_paths, resolve_paths};
use crate::error::ClientError;
use crate::host::{SuperviseConfig, open_output_log};
use crate::supervisor::{ChildGuard, Supervisor, map_send_error};

/// Why the describe probe did not produce a report.
#[derive(Debug, Error)]
pub enum DescribeError {
    #[error("describe needs the sandbox, but the launch config turns it off")]
    SandboxDisabled,

    #[error(transparent)]
    Launch(ClientError),

    #[error("mission did not load: {message}")]
    LoadError { message: String, lines: Vec<u32> },

    #[error("describe did not finish within {limit:?}; the host was killed")]
    TimedOut { limit: Duration },

    #[error("host failed during describe: {reason}")]
    HostFailed { reason: String },
}

/// The engine's creatable resource types and mission command names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DescribeReport {
    /// Creatable resource types, each with the fields the engine reported.
    pub resource_types: Vec<ResourceTypeFrame>,
    /// Mission command names.
    pub commands: Vec<String>,
    /// True when the host stopped listing resource types at its cap.
    pub resource_types_truncated: bool,
    /// True when the host stopped listing commands at its cap.
    pub commands_truncated: bool,
    /// Resource types the engine listed but could not create, so they have no fields.
    pub skipped_types: u64,
    /// Fields the engine would not report, summed over all resource types.
    pub skipped_fields: u64,
}

/// Starts a sandboxed host, asks it to describe the engine and returns the joined report.
///
/// `config.mission_script` is only used to start the host; it is not read or run.
/// `time_limit` covers the whole call, including host start-up. If it passes,
/// the host is killed and reaped before the error is returned.
pub fn describe(
    config: &LaunchConfig,
    time_limit: Duration,
) -> Result<DescribeReport, DescribeError> {
    let deadline = Instant::now() + time_limit;
    if !config.sandbox {
        return Err(DescribeError::SandboxDisabled);
    }
    let (parent_end, child) = spawn_probe(config).map_err(DescribeError::Launch)?;
    supervise_describe(
        parent_end,
        Some(child),
        SuperviseConfig::from(config),
        time_limit,
        deadline,
    )
}

/// Starts a sandboxed host for a probe (describe or sequence) and returns the
/// parent end of its socket pair with the child. The run folder gets only the host's log.
pub(crate) fn spawn_probe(config: &LaunchConfig) -> Result<(UnixStream, Child), ClientError> {
    let paths = resolve_paths(config)?;
    let mut command = command_for_paths(&paths, config.sandbox);
    let (log_out, log_err) = open_output_log(&paths.run_dir)?;
    let (parent_end, child_end) = UnixStream::pair().map_err(ClientError::SocketPair)?;
    command
        .stdin(Stdio::from(OwnedFd::from(child_end)))
        .stdout(Stdio::from(log_out))
        .stderr(Stdio::from(log_err));
    let child = command.spawn().map_err(ClientError::Spawn)?;
    Ok((parent_end, child))
}

/// Sends `describe` on an already connected stream and waits for every part.
///
/// `child` is killed and reaped on every error path that leaves it running.
pub(crate) fn supervise_describe(
    mut stream: UnixStream,
    child: Option<Child>,
    cfg: SuperviseConfig,
    time_limit: Duration,
    deadline: Instant,
) -> Result<DescribeReport, DescribeError> {
    // ChildGuard kills and reaps the child on any error before supervision starts.
    let mut child_guard = ChildGuard::new(child);
    stream
        .set_write_timeout(Some(cfg.write_timeout))
        .map_err(|source| DescribeError::Launch(ClientError::SocketPair(source)))?;
    write_action(&mut stream, ControlAction::Describe)
        .map_err(|err| DescribeError::Launch(map_send_error(err, false)))?;
    let reader_stream = stream
        .try_clone()
        .map_err(|source| DescribeError::Launch(ClientError::SocketPair(source)))?;

    let supervisor = Supervisor::new(
        child_guard.take(),
        stream,
        cfg.stop_timeout,
        cfg.exit_grace_period,
    );
    let (tx, rx) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("engine-describe-reader".to_owned())
        .spawn(move || read_frames(reader_stream, tx));
    if let Err(source) = spawned {
        supervisor.close_connection();
        supervisor.kill_and_reap_child();
        return Err(DescribeError::Launch(ClientError::Spawn(source)));
    }
    await_report(&rx, &supervisor, deadline, time_limit)
}

fn host_failed(reason: impl Into<String>) -> DescribeError {
    DescribeError::HostFailed {
        reason: reason.into(),
    }
}

/// Records the host's exit reason, then closes the socket and reaps the child in the background.
fn host_gone(supervisor: &Arc<Supervisor>, fallback: &str) -> DescribeError {
    let reason = supervisor.disconnect_reason(fallback);
    finish_detached(supervisor);
    host_failed(reason)
}

/// Parts received so far, joined in arrival order.
/// The host caps each list at 1,000 entries (see PROTOCOL.md). More is a host failure.
const MAX_ENTRIES: usize = 1000;

#[derive(Default)]
struct Collector {
    resource_types: Vec<ResourceTypeFrame>,
    commands: Vec<String>,
    skipped_fields: u64,
    summary: Option<DescribeSummaryFrame>,
}

impl Collector {
    /// Adds one part. Returns an error when a part arrives after the summary,
    /// or when the host sends more than the protocol allows.
    fn push(&mut self, part: DescribeFrame) -> Result<(), String> {
        if self.summary.is_some() {
            return Err("host sent a describe part after the summary".to_owned());
        }
        match part {
            DescribeFrame::ResourceType(frame) => {
                if frame.fields.len() > MAX_ENTRIES {
                    return Err(format!(
                        "host sent {} fields for {}, over the cap of {MAX_ENTRIES}",
                        frame.fields.len(),
                        frame.name
                    ));
                }
                if self.resource_types.len() >= MAX_ENTRIES {
                    return Err(format!("host sent more than {MAX_ENTRIES} resource types"));
                }
                self.skipped_fields = self.skipped_fields.saturating_add(frame.skipped_fields);
                self.resource_types.push(frame);
            }
            DescribeFrame::Commands(CommandsFrame { names }) => {
                if self.commands.len() + names.len() > MAX_ENTRIES {
                    return Err(format!("host sent more than {MAX_ENTRIES} command names"));
                }
                self.commands.extend(names);
            }
            DescribeFrame::Summary(summary) => self.summary = Some(summary),
        }
        Ok(())
    }

    fn finish(self) -> DescribeReport {
        let summary = self.summary.unwrap_or(DescribeSummaryFrame {
            resource_types_truncated: false,
            commands_truncated: false,
            skipped_types: 0,
        });
        DescribeReport {
            resource_types: self.resource_types,
            commands: self.commands,
            resource_types_truncated: summary.resource_types_truncated,
            commands_truncated: summary.commands_truncated,
            skipped_types: summary.skipped_types,
            skipped_fields: self.skipped_fields,
        }
    }
}

fn await_report(
    rx: &Receiver<ReaderItem>,
    supervisor: &Arc<Supervisor>,
    deadline: Instant,
    time_limit: Duration,
) -> Result<DescribeReport, DescribeError> {
    let mut collector = Collector::default();
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let item = match rx.recv_timeout(remaining) {
            Ok(item) => item,
            Err(RecvTimeoutError::Timeout) => {
                supervisor.mark_ended();
                supervisor.close_connection();
                supervisor.kill_and_reap_child();
                return Err(DescribeError::TimedOut { limit: time_limit });
            }
            Err(RecvTimeoutError::Disconnected) => Ok(None),
        };
        if let Some(outcome) = handle_item(item, &mut collector, supervisor) {
            return outcome;
        }
    }
}

/// Handles one reader item. `None` means keep waiting; `Some` is the final outcome.
fn handle_item(
    item: ReaderItem,
    collector: &mut Collector,
    supervisor: &Arc<Supervisor>,
) -> Option<Result<DescribeReport, DescribeError>> {
    match item {
        // The host logs and reports run-state while it prepares the answer.
        Ok(Some(HostFrame::Ready(_) | HostFrame::Log(_) | HostFrame::RunState(_))) => None,
        Ok(Some(HostFrame::Describe(part))) => match collector.push(part) {
            Ok(()) => None,
            Err(reason) => {
                finish_detached(supervisor);
                Some(Err(host_failed(reason)))
            }
        },
        Ok(Some(HostFrame::LoadError(frame))) => {
            finish_detached(supervisor);
            Some(Err(DescribeError::LoadError {
                message: frame.message,
                lines: frame.lines,
            }))
        }
        Ok(Some(HostFrame::End(end))) => {
            finish_detached(supervisor);
            let has_summary = collector.summary.is_some();
            let outcome = std::mem::take(collector);
            Some(match (end.status, has_summary) {
                (EndStatus::Completed, true) => Ok(outcome.finish()),
                (EndStatus::Completed, false) => {
                    Err(host_failed("host sent end before the describe summary"))
                }
                (status, _) => Err(host_failed(format!(
                    "host ended describe with status {status:?}"
                ))),
            })
        }
        Ok(Some(other)) => {
            finish_detached(supervisor);
            Some(Err(host_failed(format!(
                "unexpected frame type {} during describe",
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
