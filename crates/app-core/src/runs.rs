//! Run states, outcomes and the saved run record.
//!
//! [`RunTracker`] follows engine events and sets the outcome. It does no I/O,
//! so every rule can be tested with made-up events.

use std::collections::BTreeSet;

use engine_client::{RunEnd, RunEvent};
use engine_protocol::{
    EndStatus, LoadErrorFrame, RunState as HostRunState, SolverProgressFrame, SolverResultFrame,
    SolverStatus,
};
use serde::{Deserialize, Serialize};

use crate::audit::utc_now_rfc3339;
use crate::python_hint::{PYTHON_HINT, is_python_message, with_python_hint};
use crate::run_log::{RunLog, RunMessages};
use crate::run_plots::{PlotPointsRead, RunPlotList, RunPlots};
use crate::run_progress::{RunProgress, SolverProgressSummary};
use crate::script_facts::ScriptFacts;

/// Solver results kept in a record. Later results are counted, not kept.
pub const MAX_SOLVER_RESULTS: usize = 1000;
/// Load errors kept in a record.
pub const MAX_LOAD_ERRORS: usize = 100;
/// Characters kept from a message or a reason.
pub const MAX_TEXT_CHARS: usize = 1024;
/// Characters kept from a solver or engine name.
pub const MAX_NAME_CHARS: usize = 128;
/// Line numbers kept from one load error.
pub const MAX_LINE_NUMBERS: usize = 64;

/// Where a run is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunState {
    Queued,
    Loading,
    Running,
    Paused,
    Stopping,
    Ended,
}

/// How an ended run finished. Only `Completed` says the run can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunOutcome {
    Completed,
    Unverified,
    NotConverged,
    LoadError,
    RunError,
    Stopped,
}

/// A run as saved to `record.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    pub id: String,
    /// Mission path relative to the workspace.
    pub mission: String,
    pub script_sha256: String,
    pub engine_version: Option<String>,
    pub state: RunState,
    pub outcome: Option<RunOutcome>,
    /// UTC, RFC 3339.
    pub started: String,
    /// UTC, RFC 3339. Set when the run ends.
    pub ended: Option<String>,
    pub solver_results: Vec<SolverResultFrame>,
    pub solver_results_dropped: u64,
    #[serde(default)]
    pub solver_progress: RunProgress,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub solver_progress_summary: Vec<SolverProgressSummary>,
    pub load_errors: Vec<LoadErrorFrame>,
    pub reason: Option<String>,
    pub engine_status: Option<i32>,
    pub plot_points_dropped: u64,
    /// Engine plugins the user had turned off when the run started.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plugins_off: Vec<String>,
}

impl RunRecord {
    /// A record in the `queued` state with no results.
    #[must_use]
    pub fn queued(id: String, mission: String, script_sha256: String, started: String) -> Self {
        Self {
            id,
            mission,
            script_sha256,
            engine_version: None,
            state: RunState::Queued,
            outcome: None,
            started,
            ended: None,
            solver_results: Vec::new(),
            solver_results_dropped: 0,
            solver_progress: RunProgress::new(),
            solver_progress_summary: Vec::new(),
            load_errors: Vec::new(),
            reason: None,
            engine_status: None,
            plot_points_dropped: 0,
            plugins_off: Vec::new(),
        }
    }
}

/// Follows one run's events and sets its state and outcome.
pub struct RunTracker {
    record: RunRecord,
    facts: ScriptFacts,
    not_converged: bool,
    seen_solvers: BTreeSet<String>,
    log: RunLog,
    plots: RunPlots,
    progress: RunProgress,
}

impl RunTracker {
    #[must_use]
    pub fn new(record: RunRecord, facts: ScriptFacts) -> Self {
        let mut record = record;
        let progress = std::mem::take(&mut record.solver_progress);
        Self {
            record,
            facts,
            not_converged: false,
            seen_solvers: BTreeSet::new(),
            log: RunLog::new(),
            plots: RunPlots::new(),
            progress,
        }
    }

    #[must_use]
    pub const fn record(&self) -> &RunRecord {
        &self.record
    }

    #[must_use]
    pub fn snapshot(&self) -> RunRecord {
        let mut record = self.record.clone();
        record.solver_progress = self.progress.clone();
        record
    }

    /// Engine messages after `after_seq`. Not saved in the record.
    #[must_use]
    pub fn messages(&self, after_seq: u64) -> RunMessages {
        self.log.since(after_seq)
    }

    /// The plots of this run. Not saved in the record.
    #[must_use]
    pub fn plots(&self) -> RunPlotList {
        self.plots.list()
    }

    /// The bounded solver progress of this run.
    #[must_use]
    pub fn progress(&self) -> RunProgress {
        self.progress.clone()
    }

    /// One plot's points numbered after `after_point`. `None` for an unknown plot.
    #[must_use]
    pub fn plot_points_after(&self, plot_id: u64, after_point: u64) -> Option<PlotPointsRead> {
        self.plots.points_after(plot_id, after_point)
    }

    #[must_use]
    pub const fn state(&self) -> RunState {
        self.record.state
    }

    /// Marks a stop as requested. Late `run-state` frames no longer change the
    /// state. The caller sends the stop to the host.
    pub fn request_stop(&mut self) {
        if self.record.state != RunState::Ended {
            self.record.state = RunState::Stopping;
        }
    }

    /// Applies one engine event. Events after `Ended` change nothing.
    pub fn apply(&mut self, event: &RunEvent) {
        if self.record.state == RunState::Ended {
            return;
        }
        match event {
            RunEvent::Ready(frame) => {
                self.record.engine_version = Some(truncate_chars(&frame.version, MAX_NAME_CHARS));
            }
            RunEvent::RunState(frame) => self.host_state(frame.state),
            RunEvent::SolverResult(frame) => self.solver_result(frame),
            RunEvent::SolverProgress(frame) => self.solver_progress(frame),
            RunEvent::LoadError(frame) => self.load_error(frame),
            RunEvent::Ended(end) => self.ended(end),
            RunEvent::Log(frame) => self.log_line(&frame.text),
            RunEvent::PlotOpen(frame) => self.plots.open(frame),
            RunEvent::PlotPoints(frame) => self.plots.points(frame),
            RunEvent::PlotEnd(frame) => self.plots.end(frame),
        }
    }

    fn host_state(&mut self, state: HostRunState) {
        if self.record.state == RunState::Stopping {
            return;
        }
        self.record.state = match state {
            HostRunState::Loading => RunState::Loading,
            HostRunState::Running => RunState::Running,
            HostRunState::Paused => RunState::Paused,
        };
    }

    fn solver_result(&mut self, frame: &SolverResultFrame) {
        if frame.status == SolverStatus::NotConverged {
            self.not_converged = true;
        }
        if self.seen_solvers.len() < MAX_SOLVER_RESULTS || self.seen_solvers.contains(&frame.name) {
            self.seen_solvers.insert(frame.name.clone());
        }
        if self.record.solver_results.len() < MAX_SOLVER_RESULTS {
            self.record.solver_results.push(SolverResultFrame {
                name: truncate_chars(&frame.name, MAX_NAME_CHARS),
                status: frame.status,
                source: frame.source,
            });
        } else {
            self.record.solver_results_dropped += 1;
        }
    }

    fn solver_progress(&mut self, frame: &SolverProgressFrame) {
        self.progress.push(frame);
    }

    /// Keeps one log line. A line about a missing Python gets the plain sentence after it.
    fn log_line(&mut self, text: &str) {
        self.log.push(text);
        if is_python_message(text) {
            self.log.push(PYTHON_HINT);
        }
    }

    fn load_error(&mut self, frame: &LoadErrorFrame) {
        if self.record.load_errors.len() >= MAX_LOAD_ERRORS {
            return;
        }
        self.record.load_errors.push(LoadErrorFrame {
            message: with_python_hint(&truncate_chars(&frame.message, MAX_TEXT_CHARS)),
            lines: frame.lines.iter().copied().take(MAX_LINE_NUMBERS).collect(),
        });
    }

    fn ended(&mut self, end: &RunEnd) {
        self.record.state = RunState::Ended;
        self.record.ended = Some(utc_now_rfc3339());
        self.record.engine_status = end.engine_status;
        self.record.plot_points_dropped = end.plot_points_dropped;
        self.record.reason = end
            .reason
            .as_deref()
            .map(|reason| with_python_hint(&truncate_chars(reason, MAX_TEXT_CHARS)));
        self.record.outcome = Some(
            if end.status == EndStatus::Completed && end.engine_status != Some(1) {
                RunOutcome::RunError
            } else {
                self.outcome_for(end.status)
            },
        );
    }

    /// A source changed while the host ran, so its successful result cannot be trusted.
    pub fn invalidate_completed(&mut self, reason: &str) {
        if self.record.outcome == Some(RunOutcome::Completed) {
            self.record.outcome = Some(RunOutcome::Unverified);
            self.record.reason = Some(truncate_chars(reason, MAX_TEXT_CHARS));
        }
    }

    fn outcome_for(&self, status: EndStatus) -> RunOutcome {
        match status {
            EndStatus::LoadError => RunOutcome::LoadError,
            EndStatus::RunError => RunOutcome::RunError,
            EndStatus::Stopped => RunOutcome::Stopped,
            EndStatus::Completed => self.completed_outcome(),
        }
    }

    /// A completed run is `completed` only when every solver status is known.
    /// A failure, once seen, stays: a later converged result does not clear it.
    fn completed_outcome(&self) -> RunOutcome {
        if self.not_converged {
            RunOutcome::NotConverged
        } else if self.facts.creates_function()
            || self.solver_result_missing()
            || self.facts.may_hide_loop_failure()
        {
            RunOutcome::Unverified
        } else {
            RunOutcome::Completed
        }
    }

    /// True when a `Target` or `Optimize` has no solver result. With a name that
    /// could not be read, it is true when no result arrived at all.
    fn solver_result_missing(&self) -> bool {
        if !self.facts.has_solver_command() {
            return false;
        }
        let any_missing = self
            .facts
            .solver_names()
            .iter()
            .any(|name| !self.seen_solvers.contains(name));
        any_missing || (self.facts.solver_name_unknown() && self.seen_solvers.is_empty())
    }
}

/// Cuts `text` to at most `max` characters. Cuts on a character boundary.
#[must_use]
pub fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}
