//! Engine messages kept for one run, for the Messages panel.
//!
//! The log is bounded by count and by bytes. The oldest messages go first, and
//! the count of dropped messages is kept. Messages are not part of the saved
//! record: they exist only while the run is held in memory.

use std::collections::VecDeque;

use crate::audit::utc_now_rfc3339;
use crate::runs::truncate_chars;

/// Most messages kept for one run.
pub const MAX_LOG_LINES: usize = 2000;
/// Most bytes of message text kept for one run.
pub const MAX_LOG_BYTES: usize = 256 * 1024;
/// Characters kept from one message. A longer message is cut.
pub const MAX_LOG_LINE_CHARS: usize = 4096;

/// One engine message with its sequence number. Numbers start at 1 for each
/// run and are never reused, so a caller can poll for newer messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunMessage {
    pub seq: u64,
    pub text: String,
    /// When the window's process received the line: UTC, RFC 3339.
    pub received: String,
}

/// The messages kept for a run, and how many older ones were dropped.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunMessages {
    /// Messages dropped for the count or byte bound, over the whole run.
    pub dropped: u64,
    /// Kept messages in order, after the sequence number asked for.
    pub messages: Vec<RunMessage>,
}

/// Bounded message buffer of one run.
#[derive(Debug)]
pub struct RunLog {
    lines: VecDeque<RunMessage>,
    bytes: usize,
    dropped: u64,
    next_seq: u64,
}

impl RunLog {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            lines: VecDeque::new(),
            bytes: 0,
            dropped: 0,
            next_seq: 1,
        }
    }

    /// Adds one message, cut to `MAX_LOG_LINE_CHARS`, then drops the oldest
    /// messages until both bounds hold.
    pub fn push(&mut self, text: &str) {
        let text = truncate_chars(text, MAX_LOG_LINE_CHARS);
        let seq = self.next_seq;
        self.next_seq += 1;
        self.bytes += text.len();
        let received = utc_now_rfc3339();
        self.lines.push_back(RunMessage {
            seq,
            text,
            received,
        });
        while self.lines.len() > MAX_LOG_LINES || self.bytes > MAX_LOG_BYTES {
            let Some(old) = self.lines.pop_front() else {
                break;
            };
            self.bytes -= old.text.len();
            self.dropped += 1;
        }
    }

    /// The kept messages with a sequence number after `after_seq`. Pass 0 for all.
    #[must_use]
    pub fn since(&self, after_seq: u64) -> RunMessages {
        RunMessages {
            dropped: self.dropped,
            messages: self
                .lines
                .iter()
                .skip_while(|message| message.seq <= after_seq)
                .cloned()
                .collect(),
        }
    }
}

impl Default for RunLog {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::RunLog;

    #[test]
    fn each_message_is_stamped_with_the_utc_time_it_arrived() {
        let mut log = RunLog::new();
        log.push("first");
        let received = log.since(0).messages[0].received.clone();
        assert_eq!(
            received.len(),
            "2026-12-25T00:00:00.000Z".len(),
            "{received}"
        );
        assert!(
            received.ends_with('Z') && received.contains('T'),
            "{received}"
        );
    }
}
