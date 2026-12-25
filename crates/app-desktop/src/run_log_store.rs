//! Engine log lines of each run, kept by the window for the Messages panel.
//!
//! A poll asks `app-core` only for lines after the last sequence number kept
//! here, so a line shows once. The lines are bounded by the same count and byte
//! limits as `app-core`. Sequence numbers start at 1 and are never reused, so
//! the number of lines not held is `last_seq` minus the lines held. That count
//! covers lines dropped by `app-core` and lines dropped here.

use std::collections::{HashSet, VecDeque};

use app_core::run_log::{MAX_LOG_BYTES, MAX_LOG_LINES, RunMessage, RunMessages};
use ui::components::{EngineMessage, MessageLevel, MessageRun};

use crate::run_config::RUN_STARTED;
use crate::run_config::upsert_message_run;
use crate::run_controller::RunController;

/// The log lines of one run that the window holds.
pub(crate) struct RunLogStore {
    run_id: String,
    last_seq: u64,
    lines: VecDeque<RunMessage>,
    bytes: usize,
}

impl RunLogStore {
    fn new(run_id: &str) -> Self {
        Self {
            run_id: run_id.to_owned(),
            last_seq: 0,
            lines: VecDeque::new(),
            bytes: 0,
        }
    }

    pub(crate) fn run_id(&self) -> &str {
        &self.run_id
    }

    /// Sequence number of the last line seen. Polls ask for lines after it.
    pub(crate) fn last_seq(&self) -> u64 {
        self.last_seq
    }

    /// True once any line was seen or dropped.
    pub(crate) fn has_lines(&self) -> bool {
        self.last_seq > 0
    }

    /// Lines seen but not held: dropped by `app-core` or by this store.
    fn not_held(&self) -> u64 {
        self.last_seq - self.lines.len() as u64
    }

    /// Adds the lines after the last sequence number seen. A line already held
    /// is skipped, so applying the same read twice adds nothing. Returns true
    /// when the held lines changed.
    pub(crate) fn apply(&mut self, read: &RunMessages) -> bool {
        let mut changed = false;
        for message in &read.messages {
            if message.seq <= self.last_seq {
                continue;
            }
            self.last_seq = message.seq;
            self.bytes += message.text.len();
            self.lines.push_back(message.clone());
            changed = true;
        }
        while self.lines.len() > MAX_LOG_LINES || self.bytes > MAX_LOG_BYTES {
            let Some(old) = self.lines.pop_front() else {
                break;
            };
            self.bytes -= old.text.len();
            changed = true;
        }
        changed
    }

    /// Every line of the held log text, trimmed.
    fn text_lines(&self) -> HashSet<&str> {
        self.lines
            .iter()
            .flat_map(|message| message.text.lines())
            .map(str::trim)
            .collect()
    }

    /// The panel rows for this run: a notice when lines were not held, then the
    /// held lines in order as Info messages.
    pub(crate) fn engine_messages(&self) -> Vec<EngineMessage> {
        let not_held = self.not_held();
        let mut out = Vec::with_capacity(self.lines.len() + 1);
        if not_held > 0 {
            out.push(EngineMessage {
                level: MessageLevel::Warning,
                text: format!(
                    "{not_held} earlier engine messages were not kept. Only the latest are shown."
                ),
                line: None,
                time: None,
            });
        }
        out.extend(self.lines.iter().map(|message| EngineMessage {
            level: MessageLevel::Info,
            text: message.text.clone(),
            line: None,
            time: time_of_day(&message.received),
        }));
        out
    }
}

/// Takes out the rows that close an ended run: the app's rows with a time, after "Run started".
fn take_closing(messages: &mut Vec<EngineMessage>) -> Vec<EngineMessage> {
    let (closing, head) = std::mem::take(messages)
        .into_iter()
        .partition(|message| message.time.is_some() && message.text != RUN_STARTED);
    *messages = head;
    closing
}

/// "HH:MM:SS" of an RFC 3339 UTC stamp.
pub(crate) fn time_of_day(stamp: &str) -> Option<String> {
    let time = stamp.split_once('T')?.1.get(..8)?;
    Some(time.to_owned())
}

/// A load error repeats the engine's start-up lines, which the log already shows.
fn drop_logged(messages: &mut Vec<EngineMessage>, logged: &HashSet<&str>) {
    messages.retain(|message| {
        message.level != MessageLevel::Info || !logged.contains(message.text.trim())
    });
}

/// An error row made from the run record has no receipt time. The log holds the same line, so
/// the row takes its time, and the log's copy of a whole error row is not shown a second time.
pub(crate) fn merge_logged_errors(shown: &mut [EngineMessage], logged: &mut Vec<EngineMessage>) {
    for row in shown
        .iter_mut()
        .filter(|row| row.level == MessageLevel::Error)
    {
        // The log's copy may name the file in front of the same words.
        let first = row.text.lines().next().map(str::trim).unwrap_or_default();
        let same = logged
            .iter()
            .find(|line| !first.is_empty() && line.text.contains(first));
        if let Some(line) = same {
            row.time.clone_from(&line.time);
        }
    }
    logged.retain(|line| {
        !shown
            .iter()
            .any(|row| row.level == MessageLevel::Error && row.text.trim() == line.text.trim())
    });
}

impl RunController {
    /// The sequence number to ask for when polling `run_id`. Zero when none is held.
    pub(crate) fn log_cursor(&self, run_id: &str) -> u64 {
        self.run_log(run_id).map_or(0, RunLogStore::last_seq)
    }

    /// Applies a read of `run_id`'s lines. Returns true when the held lines changed.
    pub(crate) fn apply_run_log(&mut self, run_id: &str, read: &RunMessages) -> bool {
        if let Some(store) = self.run_logs.iter_mut().find(|s| s.run_id() == run_id) {
            return store.apply(read);
        }
        if read.messages.is_empty() {
            return false;
        }
        let mut store = RunLogStore::new(run_id);
        store.apply(read);
        self.run_logs.push(store);
        true
    }

    /// Stores the record messages of a run in the Messages list. A run is kept
    /// when it has record messages or held log lines. Log stores of runs no
    /// longer in the list are dropped. Returns true when the list changed.
    pub(crate) fn store_message_run(&mut self, run: MessageRun) -> bool {
        let has_log = self.run_log(&run.id).is_some_and(RunLogStore::has_lines);
        if run.messages.is_empty() && !has_log {
            return false;
        }
        if self.message_runs.iter().any(|existing| existing == &run) {
            return false;
        }
        upsert_message_run(&mut self.message_runs, run);
        let runs = &self.message_runs;
        self.run_logs
            .retain(|store| runs.iter().any(|run| run.id == store.run_id()));
        true
    }

    /// The runs for the Messages list: record messages, then the log lines.
    pub(crate) fn display_message_runs(&self) -> Vec<MessageRun> {
        self.message_runs
            .iter()
            .map(|run| {
                let mut shown = run.clone();
                if let Some(store) = self.run_log(&run.id) {
                    let closing = take_closing(&mut shown.messages);
                    drop_logged(&mut shown.messages, &store.text_lines());
                    let mut logged = store.engine_messages();
                    merge_logged_errors(&mut shown.messages, &mut logged);
                    shown.messages.extend(logged);
                    shown.messages.extend(closing);
                }
                shown
            })
            .collect()
    }

    fn run_log(&self, run_id: &str) -> Option<&RunLogStore> {
        self.run_logs.iter().find(|store| store.run_id() == run_id)
    }
}

#[cfg(test)]
#[path = "run_log_store_tests.rs"]
mod tests;
