//! Process launch, event streaming and control handle for a run host.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use engine_protocol::{
    ControlAction, EndFrame, EndStatus, HostFrame, LoadErrorFrame, LogFrame, PlotEndFrame,
    PlotOpenFrame, PlotPointsFrame, ProtocolError, ReadyFrame, RunStateFrame, SolverProgressFrame,
    SolverResultFrame, decode_frame, write_action,
};
use futures::SinkExt;
use futures::channel::mpsc::{self, Receiver, Sender};
use futures::executor::block_on;

use crate::config::{LaunchConfig, command_for_paths, resolve_paths};
use crate::error::ClientError;
use crate::keep_alive::SummaryChannel;
use crate::supervisor::{ChildGuard, Supervisor, lock_unpoisoned, map_send_error};

const HOST_OUTPUT_LOG: &str = "host-output.log";

/// Event emitted by a supervised run host.
#[derive(Debug, Clone, PartialEq)]
pub enum RunEvent {
    Ready(ReadyFrame),
    Log(LogFrame),
    LoadError(LoadErrorFrame),
    RunState(RunStateFrame),
    SolverResult(SolverResultFrame),
    SolverProgress(SolverProgressFrame),
    PlotOpen(PlotOpenFrame),
    PlotPoints(PlotPointsFrame),
    PlotEnd(PlotEndFrame),
    /// Always the final event, emitted exactly once.
    Ended(RunEnd),
}

/// Terminal outcome for a supervised run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunEnd {
    pub status: EndStatus,
    pub engine_status: Option<i32>,
    pub plot_points_dropped: u64,
    pub reason: Option<String>,
}

impl RunEnd {
    fn from_end_frame(frame: EndFrame) -> Self {
        Self {
            status: frame.status,
            engine_status: Some(frame.engine_status),
            plot_points_dropped: frame.plot_points_dropped,
            reason: None,
        }
    }

    fn run_error(reason: String) -> Self {
        Self {
            status: EndStatus::RunError,
            engine_status: None,
            plot_points_dropped: 0,
            reason: Some(reason),
        }
    }
}

pub(crate) struct SuperviseConfig {
    pub(crate) stop_timeout: Duration,
    pub(crate) exit_grace_period: Duration,
    pub(crate) write_timeout: Duration,
    pub(crate) event_capacity: usize,
    pub(crate) keep_alive: Option<Duration>,
}

impl From<&LaunchConfig> for SuperviseConfig {
    fn from(config: &LaunchConfig) -> Self {
        Self {
            stop_timeout: config.stop_timeout,
            exit_grace_period: config.exit_grace_period,
            write_timeout: config.write_timeout,
            event_capacity: config.event_capacity,
            keep_alive: config.keep_alive_after_end,
        }
    }
}

/// Handle to a running host process.
///
/// Dropping this handle shuts the connection down and reaps the child in the
/// background without blocking.
pub struct RunHost {
    pid: Option<u32>,
    pub(crate) supervisor: Arc<Supervisor>,
    pub(crate) summaries: Arc<SummaryChannel>,
    /// Keeps one summary request in flight at a time.
    pub(crate) summary_gate: Mutex<()>,
}

impl RunHost {
    /// Launches a sandboxed run host and returns its control handle and event stream.
    ///
    /// Refuses with [`ClientError::SandboxDisabled`] when `config.sandbox` is false.
    pub fn spawn(config: &LaunchConfig) -> Result<(Self, Receiver<RunEvent>), ClientError> {
        if !config.sandbox {
            return Err(ClientError::SandboxDisabled);
        }
        Self::spawn_launch(config)
    }

    /// Launches a run host without the sandbox, for tests that drive a fake host.
    ///
    /// Never call this from application code. The sandbox is what blocks an
    /// untrusted script, so production launches must use [`RunHost::spawn`].
    #[doc(hidden)]
    pub fn spawn_unsandboxed_for_tests(
        config: &LaunchConfig,
    ) -> Result<(Self, Receiver<RunEvent>), ClientError> {
        Self::spawn_launch(config)
    }

    fn spawn_launch(config: &LaunchConfig) -> Result<(Self, Receiver<RunEvent>), ClientError> {
        fs::create_dir_all(&config.run_dir).map_err(|source| ClientError::RunDir {
            path: config.run_dir.clone(),
            source,
        })?;
        let paths = resolve_paths(config)?;
        let mut command = command_for_paths(&paths, config.sandbox);
        let (log_out, log_err) = open_output_log(&paths.run_dir)?;
        let (parent_end, child_end) = UnixStream::pair().map_err(ClientError::SocketPair)?;
        command
            .stdin(Stdio::from(OwnedFd::from(child_end)))
            .stdout(Stdio::from(log_out))
            .stderr(Stdio::from(log_err));

        let child = command.spawn().map_err(ClientError::Spawn)?;
        supervise(parent_end, Some(child), SuperviseConfig::from(config))
    }

    /// Returns the OS process identifier of the launched host, if backed by a child process.
    #[must_use]
    pub const fn pid(&self) -> Option<u32> {
        self.pid
    }

    /// Sends the `run` control action.
    pub fn run(&self) -> Result<(), ClientError> {
        self.send_action(ControlAction::Run)
    }

    /// Sends the `pause` control action.
    pub fn pause(&self) -> Result<(), ClientError> {
        self.send_action(ControlAction::Pause)
    }

    /// Sends the `resume` control action.
    pub fn resume(&self) -> Result<(), ClientError> {
        self.send_action(ControlAction::Resume)
    }

    /// Sends `stop` and arms the watchdog to kill the host if no `end` arrives in time.
    ///
    /// The watchdog is armed even if sending `stop` fails (for example, on a write
    /// timeout because the host stopped reading), provided the host has not ended.
    pub fn stop(&self) -> Result<(), ClientError> {
        if self.summaries.is_kept_open() {
            // The run already ended; stopping closes the kept host.
            self.summaries.close(&self.supervisor);
            return Ok(());
        }
        if self.supervisor.is_ended() {
            return Err(ClientError::HostEnded);
        }
        let result = self.send_action(ControlAction::Stop);
        if !self.supervisor.is_ended() {
            Supervisor::start_stop_watchdog(&self.supervisor);
        }
        result
    }

    /// Sends a control action to the host.
    ///
    /// Returns [`ClientError::HostEnded`] once the host is gone.
    pub fn send_action(&self, action: ControlAction) -> Result<(), ClientError> {
        if self.supervisor.is_ended() || self.supervisor.child_has_exited() {
            return Err(ClientError::HostEnded);
        }
        let mut guard = lock_unpoisoned(&self.supervisor.writer);
        let Some(writer) = guard.as_mut() else {
            return Err(ClientError::HostEnded);
        };
        write_action(writer, action).map_err(|err| map_send_error(err, self.supervisor.is_ended()))
    }
}

impl Drop for RunHost {
    fn drop(&mut self) {
        self.supervisor.mark_dropped();
        self.supervisor.close_connection();
        Supervisor::spawn_graceful_reaper(&self.supervisor);
    }
}

pub(crate) fn supervise(
    stream: UnixStream,
    child: Option<Child>,
    cfg: SuperviseConfig,
) -> Result<(RunHost, Receiver<RunEvent>), ClientError> {
    // ChildGuard kills and reaps the child on any error before supervision starts.
    let mut child_guard = ChildGuard::new(child);
    let pid = child_guard.pid();
    stream
        .set_write_timeout(Some(cfg.write_timeout))
        .map_err(ClientError::SocketPair)?;
    let reader_stream = stream.try_clone().map_err(ClientError::SocketPair)?;

    let supervisor = Supervisor::new(
        child_guard.take(),
        stream,
        cfg.stop_timeout,
        cfg.exit_grace_period,
    );

    let (tx, rx) = mpsc::channel(cfg.event_capacity);
    let summaries = SummaryChannel::new(cfg.keep_alive);
    let reader_supervisor = Arc::clone(&supervisor);
    let reader_summaries = Arc::clone(&summaries);
    let spawn_result = thread::Builder::new()
        .name("engine-host-reader".to_owned())
        .spawn(move || read_loop(reader_stream, tx, &reader_supervisor, &reader_summaries));
    if let Err(source) = spawn_result {
        supervisor.close_connection();
        supervisor.kill_and_reap_child();
        return Err(ClientError::Spawn(source));
    }

    Ok((
        RunHost {
            pid,
            supervisor,
            summaries,
            summary_gate: Mutex::new(()),
        },
        rx,
    ))
}

fn read_loop(
    mut reader: UnixStream,
    mut tx: Sender<RunEvent>,
    supervisor: &Arc<Supervisor>,
    summaries: &Arc<SummaryChannel>,
) {
    let mut run_ended = false;
    loop {
        let decoded = decode_frame(&mut reader);
        if run_ended {
            if !read_after_end(decoded, supervisor, summaries) {
                return;
            }
            continue;
        }
        match decoded {
            Ok(Some(HostFrame::End(end))) => {
                finish_after_end(end, &mut tx, supervisor, summaries);
                if !summaries.enabled() {
                    return;
                }
                run_ended = true;
            }
            // A summary part is an answer to a request, never a run event or a violation.
            Ok(Some(frame @ HostFrame::Summary(_))) => {
                summaries.route(frame);
            }
            Ok(Some(frame)) => {
                let Some(event) = to_run_event(frame) else {
                    finish_unexpected_check_result(&mut tx, supervisor);
                    return;
                };
                if block_on(tx.send(event)).is_err() {
                    finish_receiver_dropped(supervisor);
                    return;
                }
            }
            Ok(None) => {
                finish_disconnect(
                    "host closed the socket before sending end",
                    &mut tx,
                    supervisor,
                );
                return;
            }
            Err(ProtocolError::UnexpectedEof) => {
                finish_disconnect(
                    "host closed the socket mid-frame before sending end",
                    &mut tx,
                    supervisor,
                );
                return;
            }
            Err(ProtocolError::Io(err)) => {
                finish_disconnect(&format!("socket read error: {err}"), &mut tx, supervisor);
                return;
            }
            Err(err) => {
                finish_protocol_error(err, &mut tx, supervisor);
                return;
            }
        }
    }
}

/// Reads after the run's `end` on a kept host. Only summary parts and the summary `end` are
/// accepted. Anything else, or a closed socket, ends the reader without a run event, because the
/// run has already reported its outcome. Returns true to keep reading.
fn read_after_end(
    decoded: Result<Option<HostFrame>, ProtocolError>,
    supervisor: &Arc<Supervisor>,
    summaries: &Arc<SummaryChannel>,
) -> bool {
    if let Ok(Some(frame @ (HostFrame::Summary(_) | HostFrame::End(_)))) = decoded
        && summaries.route(frame)
    {
        return true;
    }
    summaries.close(supervisor);
    false
}

fn finish_after_end(
    end: EndFrame,
    tx: &mut Sender<RunEvent>,
    supervisor: &Arc<Supervisor>,
    summaries: &Arc<SummaryChannel>,
) {
    supervisor.mark_ended();
    if summaries.enabled() {
        summaries.keep_open(supervisor);
    } else {
        supervisor.close_connection();
        Supervisor::spawn_graceful_reaper(supervisor);
    }
    let _ = block_on(tx.send(RunEvent::Ended(RunEnd::from_end_frame(end))));
}

fn finish_receiver_dropped(supervisor: &Supervisor) {
    let was_dropped = supervisor.is_dropped();
    supervisor.mark_ended();
    supervisor.close_connection();
    if !was_dropped {
        supervisor.kill_and_reap_child();
    }
}

fn finish_protocol_error(err: ProtocolError, tx: &mut Sender<RunEvent>, supervisor: &Supervisor) {
    let was_dropped = supervisor.is_dropped();
    supervisor.mark_ended();
    supervisor.close_connection();
    if !was_dropped {
        supervisor.kill_and_reap_child();
    }
    let _ = block_on(tx.send(RunEvent::Ended(RunEnd::run_error(format!(
        "protocol error: {err}"
    )))));
}

/// A run host never sends `check-result`; if one arrives the run is an error.
fn finish_unexpected_check_result(tx: &mut Sender<RunEvent>, supervisor: &Arc<Supervisor>) {
    let was_dropped = supervisor.is_dropped();
    supervisor.mark_ended();
    supervisor.close_connection();
    if !was_dropped {
        supervisor.kill_and_reap_child();
    }
    let _ = block_on(tx.send(RunEvent::Ended(RunEnd::run_error(
        "host sent check-result during a run".to_owned(),
    ))));
}

fn finish_disconnect(fallback: &str, tx: &mut Sender<RunEvent>, supervisor: &Arc<Supervisor>) {
    let reason = supervisor.disconnect_reason(fallback);
    let was_dropped = supervisor.is_dropped();
    supervisor.mark_ended();
    supervisor.close_connection();
    if !was_dropped && supervisor.has_child() {
        Supervisor::spawn_graceful_reaper(supervisor);
    }
    let _ = block_on(tx.send(RunEvent::Ended(RunEnd::run_error(reason))));
}

/// Maps a frame to a run event. `None` for `check-result` and `describe`, which have no run event.
pub(crate) fn to_run_event(frame: HostFrame) -> Option<RunEvent> {
    Some(match frame {
        HostFrame::Ready(v) => RunEvent::Ready(v),
        HostFrame::Log(v) => RunEvent::Log(v),
        HostFrame::LoadError(v) => RunEvent::LoadError(v),
        HostFrame::RunState(v) => RunEvent::RunState(v),
        HostFrame::SolverResult(v) => RunEvent::SolverResult(v),
        HostFrame::SolverProgress(v) => RunEvent::SolverProgress(v),
        HostFrame::PlotOpen(v) => RunEvent::PlotOpen(v),
        HostFrame::PlotPoints(v) => RunEvent::PlotPoints(v),
        HostFrame::PlotEnd(v) => RunEvent::PlotEnd(v),
        HostFrame::End(v) => RunEvent::Ended(RunEnd::from_end_frame(v)),
        HostFrame::CheckResult(_)
        | HostFrame::Describe(_)
        | HostFrame::Summary(_)
        | HostFrame::Sequence(_) => {
            return None;
        }
    })
}

pub(crate) fn open_output_log(run_dir: &Path) -> Result<(File, File), ClientError> {
    let log_path = run_dir.join(HOST_OUTPUT_LOG);
    match fs::remove_file(&log_path) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(ClientError::OutputLog {
                path: log_path,
                source,
            });
        }
    }
    let stdout = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&log_path)
        .map_err(|source| ClientError::OutputLog {
            path: log_path.clone(),
            source,
        })?;
    let stderr = stdout
        .try_clone()
        .map_err(|source| ClientError::OutputLog {
            path: log_path,
            source,
        })?;
    Ok((stdout, stderr))
}
