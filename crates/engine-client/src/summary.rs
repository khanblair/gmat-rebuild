//! Command summary request: asks a host that finished a run for the spacecraft state after each command.
//!
//! The call works on a connected stream and reads until `end` or an `error` part,
//! within a deadline. It runs no mission and writes no file.

use std::io::{self, ErrorKind};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

use engine_protocol::{
    CommandSummaryFrame, CommandSummaryRequest, EndStatus, HostFrame, ProtocolError,
    SummaryEndFrame, SummaryFrame, decode_frame, encode_summary_request,
};
use thiserror::Error;

/// The host caps the command list at 1,000 entries (see PROTOCOL.md).
pub(crate) const MAX_COMMANDS: usize = 1000;
/// The host cuts one command's text at 64 KiB (see PROTOCOL.md).
pub(crate) const MAX_COMMAND_TEXT: usize = 64 * 1024;
/// Most text bytes a conforming answer can hold: every command at its text cap.
pub(crate) const MAX_TOTAL_TEXT: usize = MAX_COMMANDS * MAX_COMMAND_TEXT;

/// Why a summary request did not produce a list.
#[derive(Debug, Error)]
pub enum SummaryError {
    /// The host answered with an `error` part, such as no finished run or an unknown coordinate system.
    #[error("host refused the summary request: {message}")]
    Refused { message: String },

    /// The answer did not arrive within the deadline.
    #[error("summary request did not finish within {limit:?}")]
    TimedOut { limit: Duration },

    /// The answer broke the protocol, or the stream ended before the answer was complete.
    #[error("summary request failed: {reason}")]
    HostFailed { reason: String },
}

/// The summaries of a finished run, in mission order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSummaries {
    /// One entry per command the host sent, with indexes in increasing order.
    pub commands: Vec<CommandSummaryFrame>,
    /// Commands in the mission sequence, whether or not all were sent.
    pub command_count: usize,
    /// True when the host stopped sending commands at its cap.
    pub commands_truncated: bool,
}

/// Sends a summary request on `stream` and reads the answer up to `end` or `error`.
///
/// `timeout` covers the whole call: the request write and every read. When it
/// passes, the call returns [`SummaryError::TimedOut`]; the caller decides what to do with the stream.
pub fn request_command_summaries(
    stream: &mut UnixStream,
    request: &CommandSummaryRequest,
    timeout: Duration,
) -> Result<CommandSummaries, SummaryError> {
    let deadline = Instant::now() + timeout;
    let bytes = encode_summary_request(request).map_err(|err| host_failed(err.to_string()))?;
    set_timeout(stream.set_write_timeout(Some(timeout)), timeout)?;
    io::Write::write_all(stream, &bytes).map_err(|err| write_failed(err, timeout))?;

    let mut collector = Collector::new(request);
    loop {
        let remaining = remaining_time(deadline, timeout)?;
        set_timeout(stream.set_read_timeout(Some(remaining)), timeout)?;
        let frame = match decode_frame(stream) {
            Ok(Some(frame)) => frame,
            Ok(None) => return Err(host_failed("host closed the socket before sending end")),
            Err(ProtocolError::Io(err)) if is_timeout(&err) => {
                return Err(SummaryError::TimedOut { limit: timeout });
            }
            Err(err) => return Err(read_failed(err)),
        };
        if let Some(outcome) = collector.push(frame) {
            return outcome;
        }
    }
}

fn remaining_time(deadline: Instant, limit: Duration) -> Result<Duration, SummaryError> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(SummaryError::TimedOut { limit });
    }
    Ok(remaining)
}

fn is_timeout(err: &io::Error) -> bool {
    matches!(err.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

pub(crate) fn write_failed(err: io::Error, limit: Duration) -> SummaryError {
    if is_timeout(&err) {
        return SummaryError::TimedOut { limit };
    }
    host_failed(format!("could not send the request: {err}"))
}

fn set_timeout(result: io::Result<()>, limit: Duration) -> Result<(), SummaryError> {
    result.map_err(|err| host_failed(format!("could not set the deadline ({limit:?}): {err}")))
}

/// Which answer the request expects: the whole list, or one command by position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expect {
    List,
    Single(usize),
}

/// Parts received so far. `push` returns the final outcome when the answer ends or fails.
pub(crate) struct Collector {
    expect: Expect,
    commands: Vec<CommandSummaryFrame>,
    text_bytes: usize,
    summary_end: Option<SummaryEndFrame>,
}

impl Collector {
    pub(crate) fn new(request: &CommandSummaryRequest) -> Self {
        Self {
            expect: request.command.map_or(Expect::List, Expect::Single),
            commands: Vec::new(),
            text_bytes: 0,
            summary_end: None,
        }
    }

    pub(crate) fn push(
        &mut self,
        frame: HostFrame,
    ) -> Option<Result<CommandSummaries, SummaryError>> {
        match frame {
            HostFrame::Summary(SummaryFrame::Command(part)) => {
                self.add_command(part).err().map(Err)
            }
            HostFrame::Summary(SummaryFrame::SummaryEnd(end)) => {
                if self.summary_end.is_some() {
                    return Some(Err(host_failed("host sent two summary ends")));
                }
                self.summary_end = Some(end);
                None
            }
            HostFrame::Summary(SummaryFrame::Error(error)) => Some(Err(SummaryError::Refused {
                message: error.message,
            })),
            HostFrame::End(end) => Some(self.finish(end.status)),
            other => Some(Err(host_failed(format!(
                "unexpected frame type {} during a summary request",
                other.frame_type()
            )))),
        }
    }

    fn add_command(&mut self, part: CommandSummaryFrame) -> Result<(), SummaryError> {
        if self.summary_end.is_some() {
            return Err(host_failed("host sent a command after the summary end"));
        }
        if part.summary.len() > MAX_COMMAND_TEXT {
            return Err(host_failed(format!(
                "host sent {} bytes of text for one command, over the cap of {MAX_COMMAND_TEXT}",
                part.summary.len()
            )));
        }
        self.text_bytes += part.summary.len();
        if self.text_bytes > MAX_TOTAL_TEXT {
            return Err(host_failed(format!(
                "host sent more than {MAX_TOTAL_TEXT} bytes of summary text"
            )));
        }
        match self.expect {
            Expect::Single(index) if part.index != index || !self.commands.is_empty() => {
                return Err(host_failed(format!(
                    "host sent command {} for a request about command {index}",
                    part.index
                )));
            }
            Expect::Single(_) => {}
            Expect::List => {
                if self.commands.len() >= MAX_COMMANDS {
                    return Err(host_failed(format!(
                        "host sent more than {MAX_COMMANDS} commands"
                    )));
                }
                if self
                    .commands
                    .last()
                    .is_some_and(|last| part.index <= last.index)
                {
                    return Err(host_failed("host sent command summaries out of order"));
                }
            }
        }
        self.commands.push(part);
        Ok(())
    }

    fn finish(&mut self, status: EndStatus) -> Result<CommandSummaries, SummaryError> {
        let Some(list) = self.summary_end else {
            return Err(host_failed("host sent end before the summary end"));
        };
        if status != EndStatus::Completed {
            return Err(host_failed(format!(
                "host ended the summary with status {status:?}"
            )));
        }
        self.check_counts(list)?;
        Ok(CommandSummaries {
            commands: std::mem::take(&mut self.commands),
            command_count: list.commands,
            commands_truncated: list.commands_truncated,
        })
    }

    /// Checks the parts against the summary end: the count, the truncation flag and each index.
    fn check_counts(&self, list: SummaryEndFrame) -> Result<(), SummaryError> {
        let expected = match self.expect {
            Expect::Single(index) => {
                if index >= list.commands {
                    return Err(host_failed(
                        "host sent a command position that does not exist",
                    ));
                }
                1
            }
            Expect::List => {
                if list.commands_truncated != (list.commands > MAX_COMMANDS) {
                    return Err(host_failed("summary end has the wrong truncation flag"));
                }
                list.commands.min(MAX_COMMANDS)
            }
        };
        if self.commands.len() != expected {
            return Err(host_failed(format!(
                "host sent {} command parts, summary end expects {expected}",
                self.commands.len()
            )));
        }
        if let Some(bad) = self
            .commands
            .iter()
            .find(|part| part.index >= list.commands)
        {
            return Err(host_failed(format!(
                "host sent command index {} beyond the count {}",
                bad.index, list.commands
            )));
        }
        Ok(())
    }
}

fn host_failed(reason: impl Into<String>) -> SummaryError {
    SummaryError::HostFailed {
        reason: reason.into(),
    }
}

fn read_failed(err: ProtocolError) -> SummaryError {
    host_failed(format!("bad frame from host: {err}"))
}
