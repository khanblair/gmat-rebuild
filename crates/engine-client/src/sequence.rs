//! Mission sequence probe: asks a sandboxed host for the commands of a loaded script, in mission-tree order.
//!
//! Like the describe probe, no mission runs. The host answers in parts, which this
//! module joins into one tree. Every list is capped, and one deadline covers the whole call.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::process::Child;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use engine_protocol::{
    ControlAction, EndStatus, HostFrame, ProtocolError, SequenceCommandFrame, SequenceEndFrame,
    SequenceFrame, encode_action,
};
use thiserror::Error;

use crate::check::{ReaderItem, finish_detached, read_frames};
use crate::config::LaunchConfig;
use crate::describe::spawn_probe;
use crate::error::ClientError;
use crate::host::SuperviseConfig;
use crate::supervisor::{ChildGuard, Supervisor, map_send_error};

/// The host reads at most 1,000 commands per answer (see PROTOCOL.md).
pub(crate) const MAX_NODES: usize = 1000;
/// The host reads branches at most 32 levels deep (see PROTOCOL.md).
pub(crate) const MAX_DEPTH: usize = 32;
/// The host cuts one command's script text at 64 KiB (see PROTOCOL.md).
pub(crate) const MAX_TEXT: usize = 64 * 1024;
/// Most text bytes a conforming answer can hold: every command at its text cap.
pub(crate) const MAX_TOTAL_TEXT: usize = MAX_NODES * MAX_TEXT;

/// Why the sequence probe did not produce a tree.
#[derive(Debug, Error)]
pub enum SequenceError {
    #[error("sequence needs the sandbox, but the launch config turns it off")]
    SandboxDisabled,

    #[error(transparent)]
    Launch(ClientError),

    #[error("script did not load: {message}")]
    LoadError { message: String, lines: Vec<u32> },

    #[error("host refused the sequence request: {message}")]
    Refused { message: String },

    #[error("sequence did not finish within {limit:?}; the host was killed")]
    TimedOut { limit: Duration },

    #[error("host failed during the sequence request: {reason}")]
    HostFailed { reason: String },
}

/// One command of a mission sequence, with the commands nested under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceNode {
    /// GMAT command type, for example `Propagate`.
    pub command_type: String,
    /// The name GMAT's mission tree shows for the command.
    pub name: String,
    /// The command's own script text.
    pub script: String,
    /// True when the host cut the script text at its cap.
    pub script_truncated: bool,
    /// True when the host did not read this branch's children (beyond the depth cap).
    pub children_truncated: bool,
    /// Child commands of a branch command, in order. Empty for other commands.
    pub children: Vec<SequenceNode>,
}

/// The mission sequence of a loaded script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceReport {
    /// Top-level commands in mission order.
    pub commands: Vec<SequenceNode>,
    /// Commands the host read in total, nested ones included, whether or not all were sent.
    pub command_count: usize,
    /// True when the host sent only the first 1,000 commands.
    pub commands_truncated: bool,
    /// True when some branch was deeper than the host reads.
    pub depth_truncated: bool,
}

/// Loads the script in `config`, asks the host for its mission sequence and returns the tree.
///
/// `config.mission_script` is loaded but no mission step runs. `time_limit` covers the
/// whole call, including host start-up. If it passes, the host is killed and reaped
/// before the error is returned.
pub fn read_sequence(
    config: &LaunchConfig,
    time_limit: Duration,
) -> Result<SequenceReport, SequenceError> {
    let deadline = Instant::now() + time_limit;
    if !config.sandbox {
        return Err(SequenceError::SandboxDisabled);
    }
    let (parent_end, child) = spawn_probe(config).map_err(SequenceError::Launch)?;
    supervise_sequence(
        parent_end,
        Some(child),
        SuperviseConfig::from(config),
        time_limit,
        deadline,
    )
}

/// Sends `sequence` on an already connected stream and waits for the whole answer.
///
/// `child` is killed and reaped on every error path that leaves it running.
pub(crate) fn supervise_sequence(
    mut stream: UnixStream,
    child: Option<Child>,
    cfg: SuperviseConfig,
    time_limit: Duration,
    deadline: Instant,
) -> Result<SequenceReport, SequenceError> {
    // ChildGuard kills and reaps the child on any error before supervision starts.
    let mut child_guard = ChildGuard::new(child);
    stream
        .set_write_timeout(Some(cfg.write_timeout))
        .map_err(|source| SequenceError::Launch(ClientError::SocketPair(source)))?;
    let bytes = encode_action(ControlAction::Sequence)
        .map_err(|err| SequenceError::Launch(map_send_error(err, false)))?;
    stream.write_all(&bytes).map_err(|source| {
        SequenceError::Launch(map_send_error(ProtocolError::Io(source), false))
    })?;
    let reader_stream = stream
        .try_clone()
        .map_err(|source| SequenceError::Launch(ClientError::SocketPair(source)))?;

    let supervisor = Supervisor::new(
        child_guard.take(),
        stream,
        cfg.stop_timeout,
        cfg.exit_grace_period,
    );
    let (tx, rx) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("engine-sequence-reader".to_owned())
        .spawn(move || read_frames(reader_stream, tx));
    if let Err(source) = spawned {
        supervisor.close_connection();
        supervisor.kill_and_reap_child();
        return Err(SequenceError::Launch(ClientError::Spawn(source)));
    }
    await_answer(&rx, &supervisor, deadline, time_limit)
}

fn host_failed(reason: impl Into<String>) -> SequenceError {
    SequenceError::HostFailed {
        reason: reason.into(),
    }
}

/// Parts received so far. Nodes are kept in the order they arrive, which is mission-tree order.
#[derive(Default)]
struct Collector {
    frames: Vec<SequenceCommandFrame>,
    children: Vec<Vec<usize>>,
    roots: Vec<usize>,
    text_bytes: usize,
    sequence_end: Option<SequenceEndFrame>,
}

impl Collector {
    /// Adds one command part, checking its position and caps.
    fn add_command(&mut self, frame: SequenceCommandFrame) -> Result<(), String> {
        if self.sequence_end.is_some() {
            return Err("host sent a command after the sequence end".to_owned());
        }
        if frame.index != self.frames.len() {
            return Err(format!(
                "host sent command {} where {} was due",
                frame.index,
                self.frames.len()
            ));
        }
        if self.frames.len() >= MAX_NODES {
            return Err(format!("host sent more than {MAX_NODES} commands"));
        }
        if frame.depth > MAX_DEPTH {
            return Err(format!("host sent a command at depth {}", frame.depth));
        }
        if frame.script.len() > MAX_TEXT || frame.name.len() > MAX_TEXT {
            return Err("host sent a command text over the cap".to_owned());
        }
        self.text_bytes += frame.script.len() + frame.name.len();
        if self.text_bytes > MAX_TOTAL_TEXT {
            return Err(format!(
                "host sent more than {MAX_TOTAL_TEXT} bytes of text"
            ));
        }
        if frame.children_truncated && (!frame.has_children || frame.depth != MAX_DEPTH) {
            return Err("host flagged children that the depth cap does not explain".to_owned());
        }
        match frame.parent {
            None if frame.depth != 0 => {
                return Err("host sent a nested command with no parent".to_owned());
            }
            None => self.roots.push(frame.index),
            Some(parent) => {
                let Some(owner) = self.frames.get(parent) else {
                    return Err(format!("host sent a parent {parent} that is not earlier"));
                };
                if !owner.has_children || frame.depth != owner.depth + 1 {
                    return Err("host sent a command under a node that cannot hold it".to_owned());
                }
                self.children[parent].push(frame.index);
            }
        }
        self.children.push(Vec::new());
        self.frames.push(frame);
        Ok(())
    }

    /// Checks the sequence end against the parts received.
    fn check_end(&self, end: SequenceEndFrame) -> Result<(), String> {
        if end.commands < self.frames.len() {
            return Err("sequence end counts fewer commands than were sent".to_owned());
        }
        if end.commands_truncated != (end.commands > MAX_NODES) {
            return Err("sequence end has the wrong truncation flag".to_owned());
        }
        if self.frames.len() != end.commands.min(MAX_NODES) {
            return Err(format!(
                "host sent {} commands, sequence end expects {}",
                self.frames.len(),
                end.commands.min(MAX_NODES)
            ));
        }
        let any_cut = self.frames.iter().any(|frame| frame.children_truncated);
        if any_cut && !end.depth_truncated {
            return Err("sequence end hides a depth cut".to_owned());
        }
        Ok(())
    }

    /// Joins the parts into the nested tree. Returns None if a node is not reachable from a root.
    fn finish(self, end: SequenceEndFrame) -> Option<SequenceReport> {
        let mut frames: Vec<Option<SequenceCommandFrame>> =
            self.frames.into_iter().map(Some).collect();
        let mut commands = Vec::with_capacity(self.roots.len());
        for &root in &self.roots {
            commands.push(build_node(root, &mut frames, &self.children)?);
        }
        Some(SequenceReport {
            commands,
            command_count: end.commands,
            commands_truncated: end.commands_truncated,
            depth_truncated: end.depth_truncated,
        })
    }
}

/// Builds one node and, recursively, its children. Each node is taken once.
fn build_node(
    index: usize,
    frames: &mut [Option<SequenceCommandFrame>],
    children: &[Vec<usize>],
) -> Option<SequenceNode> {
    let frame = frames.get_mut(index)?.take()?;
    let mut nested = Vec::with_capacity(children[index].len());
    for &child in &children[index] {
        nested.push(build_node(child, frames, children)?);
    }
    Some(SequenceNode {
        command_type: frame.command_type,
        name: frame.name,
        script: frame.script,
        script_truncated: frame.script_truncated,
        children_truncated: frame.children_truncated,
        children: nested,
    })
}

/// Handles one part. `None` means keep waiting; `Some` is the final outcome.
fn handle_frame(
    frame: HostFrame,
    collector: &mut Collector,
) -> Option<Result<SequenceReport, SequenceError>> {
    match frame {
        HostFrame::Ready(_) | HostFrame::Log(_) | HostFrame::RunState(_) => None,
        HostFrame::Sequence(SequenceFrame::Command(part)) => match collector.add_command(part) {
            Ok(()) => None,
            Err(reason) => Some(Err(host_failed(reason))),
        },
        HostFrame::Sequence(SequenceFrame::SequenceEnd(end)) => {
            if collector.sequence_end.is_some() {
                return Some(Err(host_failed("host sent two sequence ends")));
            }
            match collector.check_end(end) {
                Ok(()) => {
                    collector.sequence_end = Some(end);
                    None
                }
                Err(reason) => Some(Err(host_failed(reason))),
            }
        }
        HostFrame::Sequence(SequenceFrame::Error(error)) => Some(Err(SequenceError::Refused {
            message: error.message,
        })),
        HostFrame::LoadError(frame) => Some(Err(SequenceError::LoadError {
            message: frame.message,
            lines: frame.lines,
        })),
        HostFrame::End(end) => Some(finish_end(end.status, collector)),
        other => Some(Err(host_failed(format!(
            "unexpected frame type {} during a sequence request",
            other.frame_type()
        )))),
    }
}

fn finish_end(
    status: EndStatus,
    collector: &mut Collector,
) -> Result<SequenceReport, SequenceError> {
    let Some(end) = collector.sequence_end else {
        return Err(host_failed("host sent end before the sequence end"));
    };
    if status != EndStatus::Completed {
        return Err(host_failed(format!(
            "host ended the sequence with status {status:?}"
        )));
    }
    let taken = std::mem::take(collector);
    taken
        .finish(end)
        .ok_or_else(|| host_failed("host sent a command that no branch holds"))
}

fn await_answer(
    rx: &Receiver<ReaderItem>,
    supervisor: &Arc<Supervisor>,
    deadline: Instant,
    time_limit: Duration,
) -> Result<SequenceReport, SequenceError> {
    let mut collector = Collector::default();
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let item = match rx.recv_timeout(remaining) {
            Ok(item) => item,
            Err(RecvTimeoutError::Timeout) => {
                supervisor.mark_ended();
                supervisor.close_connection();
                supervisor.kill_and_reap_child();
                return Err(SequenceError::TimedOut { limit: time_limit });
            }
            Err(RecvTimeoutError::Disconnected) => Ok(None),
        };
        if let Some(outcome) = handle_item(item, &mut collector, supervisor) {
            return outcome;
        }
    }
}

fn handle_item(
    item: ReaderItem,
    collector: &mut Collector,
    supervisor: &Arc<Supervisor>,
) -> Option<Result<SequenceReport, SequenceError>> {
    match item {
        Ok(Some(frame)) => {
            let outcome = handle_frame(frame, collector);
            if outcome.is_some() {
                finish_detached(supervisor);
            }
            outcome
        }
        Ok(None) => {
            let reason = supervisor.disconnect_reason("host closed the socket before sending end");
            finish_detached(supervisor);
            Some(Err(host_failed(reason)))
        }
        Err(err) => {
            supervisor.mark_ended();
            supervisor.close_connection();
            supervisor.kill_and_reap_child();
            Some(Err(host_failed(format!("bad frame from host: {err}"))))
        }
    }
}
