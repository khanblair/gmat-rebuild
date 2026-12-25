//! Plain data model, sorting, and row flattening for `OutputTree`.

use std::collections::BTreeSet;

use gpui_kit::{Hsla, assets::IconName as LucideIcon, component::Theme};

use crate::{icons::Glyph, tokens::ROW_HEIGHT};

pub(crate) const RUN_ROW_HEIGHT: f32 = ROW_HEIGHT;
pub(crate) const RUN_ROW_WITH_REASON_HEIGHT: f32 = 40.0;

/// Outcome of a mission run. Only [`RunOutcome::Completed`] represents success.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOutcome {
    Completed,
    Unverified,
    NotConverged,
    LoadError,
    RunError,
    Stopped,
}

impl RunOutcome {
    pub const ALL: &'static [Self] = &[
        Self::Completed,
        Self::Unverified,
        Self::NotConverged,
        Self::LoadError,
        Self::RunError,
        Self::Stopped,
    ];

    /// Plain-English outcome label shown next to the icon.
    pub fn label(self) -> &'static str {
        match self {
            Self::Completed => "Succeeded",
            Self::Unverified => "Unverified",
            Self::NotConverged => "Not converged",
            Self::LoadError => "Load error",
            Self::RunError => "Run error",
            Self::Stopped => "Stopped",
        }
    }

    /// Lucide icon paired with the label so meaning never relies on color alone.
    pub fn icon(self) -> LucideIcon {
        match self {
            Self::Completed => LucideIcon::CircleCheck,
            Self::Unverified => LucideIcon::CircleQuestionMark,
            Self::NotConverged => LucideIcon::TriangleAlert,
            Self::LoadError | Self::RunError => LucideIcon::CircleX,
            Self::Stopped => LucideIcon::Square,
        }
    }

    /// The interface icon paired with the label so meaning never relies on color alone.
    pub fn glyph(self) -> Glyph {
        match self {
            Self::Completed => Glyph::Ok,
            Self::Unverified => Glyph::Info,
            Self::NotConverged => Glyph::Warn,
            Self::LoadError | Self::RunError => Glyph::Err,
            Self::Stopped => Glyph::Stop,
        }
    }

    /// Theme color for this outcome. Only `Completed` uses `success`.
    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Completed => theme.success,
            Self::NotConverged => theme.warning,
            Self::LoadError | Self::RunError => theme.danger,
            Self::Unverified | Self::Stopped => theme.muted_foreground,
        }
    }

    /// Returns true only for `Completed`.
    pub fn is_success(self) -> bool {
        matches!(self, Self::Completed)
    }
}

/// Kind of output file produced by a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOutputFileKind {
    Report,
    Plot,
    /// An engine log file: extension `log`, or a name starting with `GmatLog`.
    Log,
    Other,
}

impl RunOutputFileKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Report => "Report",
            Self::Plot => "Plot",
            Self::Log => "Log",
            Self::Other => "File",
        }
    }

    pub fn icon(self) -> LucideIcon {
        match self {
            Self::Report | Self::Log | Self::Other => LucideIcon::FileText,
            Self::Plot => LucideIcon::Activity,
        }
    }
}

/// One output file belonging to a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutputFile {
    pub id: String,
    pub name: String,
    pub kind: RunOutputFileKind,
}

/// Plain data describing one mission run shown in `OutputTree`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRecord {
    pub id: String,
    pub mission_name: String,
    /// UTC start time formatted for display and descending lexicographic sort.
    pub started_at: String,
    pub outcome: RunOutcome,
    pub reason: Option<String>,
    pub files: Vec<RunOutputFile>,
}

/// Current selection inside `OutputTree`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputSelection {
    Run { run_id: String },
    Logs { run_id: String },
    File { run_id: String, file_id: String },
    Record { run_id: String },
    Plot { run_id: String, name: String },
}

/// One plot of a run, as the tree lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunPlotKind {
    Orbit,
    Xy,
    GroundTrack,
    Display,
}

/// A plot a run wrote, for its row under the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunPlot {
    pub name: String,
    pub kind: RunPlotKind,
}

/// Data state displayed by `OutputTree`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputTreeState {
    Empty,
    Loading,
    Filled(Vec<RunRecord>),
    Error(String),
}

/// Events emitted when a user selects, expands, or opens a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputTreeEvent {
    Select(OutputSelection),
    OpenFile {
        run_id: String,
        file_id: String,
    },
    ToggleRun {
        run_id: String,
    },
    /// The record of a run is wanted.
    OpenRecord {
        run_id: String,
    },
    /// One plot of a run is wanted.
    OpenPlot {
        run_id: String,
        name: String,
    },
}

/// Flattened row rendered inside `OutputTree`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputTreeRow {
    Run {
        run_id: String,
        mission_name: String,
        started_at: String,
        outcome: RunOutcome,
        reason: Option<String>,
        file_count: usize,
        expanded: bool,
    },
    /// The folded row for a run's engine log files.
    Logs {
        run_id: String,
        count: usize,
        expanded: bool,
    },
    File {
        run_id: String,
        file_id: String,
        name: String,
        kind: RunOutputFileKind,
    },
    /// The row that opens a run's record.
    Record { run_id: String },
    /// The row that opens one of a run's plots.
    Plot { run_id: String, plot: RunPlot },
}

impl OutputTreeRow {
    pub(crate) fn height_px(&self) -> f32 {
        match self {
            Self::Run {
                reason: Some(_), ..
            } => RUN_ROW_WITH_REASON_HEIGHT,
            Self::Run { reason: None, .. } => RUN_ROW_HEIGHT,
            Self::Logs { .. } | Self::File { .. } | Self::Record { .. } | Self::Plot { .. } => {
                ROW_HEIGHT
            }
        }
    }

    pub(crate) fn selection(&self) -> OutputSelection {
        match self {
            Self::Run { run_id, .. } => OutputSelection::Run {
                run_id: run_id.clone(),
            },
            Self::Logs { run_id, .. } => OutputSelection::Logs {
                run_id: run_id.clone(),
            },
            Self::File {
                run_id, file_id, ..
            } => OutputSelection::File {
                run_id: run_id.clone(),
                file_id: file_id.clone(),
            },
            Self::Record { run_id } => OutputSelection::Record {
                run_id: run_id.clone(),
            },
            Self::Plot { run_id, plot } => OutputSelection::Plot {
                run_id: run_id.clone(),
                name: plot.name.clone(),
            },
        }
    }

    pub(crate) fn accessibility_label(&self) -> String {
        match self {
            Self::Run {
                mission_name,
                started_at,
                outcome,
                reason,
                ..
            } => match reason {
                Some(detail) => format!(
                    "{mission_name}, {started_at}, {}, {detail}",
                    outcome.label()
                ),
                None => format!("{mission_name}, {started_at}, {}", outcome.label()),
            },
            Self::Logs {
                count, expanded, ..
            } => {
                let state = if *expanded { "expanded" } else { "collapsed" };
                format!("Logs, {count} files, {state}")
            }
            Self::File { name, kind, .. } => format!("{}: {name}", kind.label()),
            Self::Record { .. } => "Run record".to_owned(),
            Self::Plot { plot, .. } => format!("Plot: {}", plot.name),
        }
    }
}

/// Returns references to `runs` sorted newest first by `started_at`.
pub fn sorted_runs_newest_first(runs: &[RunRecord]) -> Vec<&RunRecord> {
    let mut sorted: Vec<&RunRecord> = runs.iter().collect();
    sorted.sort_by(|a, b| {
        b.started_at
            .cmp(&a.started_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    sorted
}

/// Key of a run's Logs row in the expanded set. It is kept apart from the run's own key.
pub(crate) fn logs_key(run_id: &str) -> String {
    format!("{run_id}/logs")
}

fn run_row(run: &RunRecord, expanded: bool) -> OutputTreeRow {
    let reason = run
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    OutputTreeRow::Run {
        run_id: run.id.clone(),
        mission_name: run.mission_name.clone(),
        started_at: run.started_at.clone(),
        outcome: run.outcome,
        reason,
        file_count: run.files.len(),
        expanded,
    }
}

fn file_row(run_id: &str, file: &RunOutputFile) -> OutputTreeRow {
    OutputTreeRow::File {
        run_id: run_id.to_owned(),
        file_id: file.id.clone(),
        name: file.name.clone(),
        kind: file.kind,
    }
}

/// Adds the files of one run: reports and plots, then other files, then one Logs row for
/// the log files, with those files under it when `logs_open`. No Logs row is added without logs.
fn push_run_files(
    rows: &mut Vec<OutputTreeRow>,
    run_id: &str,
    files: &[&RunOutputFile],
    logs_open: bool,
) {
    let (logs, mut others): (Vec<&RunOutputFile>, Vec<&RunOutputFile>) = files
        .iter()
        .copied()
        .partition(|file| file.kind == RunOutputFileKind::Log);
    // A stable sort, so each group keeps the order the run lists.
    others.sort_by_key(|file| file.kind == RunOutputFileKind::Other);
    rows.extend(others.into_iter().map(|file| file_row(run_id, file)));
    if logs.is_empty() {
        return;
    }
    rows.push(OutputTreeRow::Logs {
        run_id: run_id.to_owned(),
        count: logs.len(),
        expanded: logs_open,
    });
    if logs_open {
        rows.extend(logs.into_iter().map(|file| file_row(run_id, file)));
    }
}

/// Flattens runs (newest first) and their expanded files into visible tree rows.
pub fn flatten_output_rows(runs: &[RunRecord], expanded: &BTreeSet<String>) -> Vec<OutputTreeRow> {
    let mut rows = Vec::new();
    for run in sorted_runs_newest_first(runs) {
        let is_expanded = expanded.contains(&run.id);
        rows.push(run_row(run, is_expanded));
        if is_expanded {
            let files: Vec<&RunOutputFile> = run.files.iter().collect();
            let logs_open = expanded.contains(&logs_key(&run.id));
            push_run_files(&mut rows, &run.id, &files, logs_open);
        }
    }
    rows
}

/// Flattens like [`flatten_output_rows`], but keeps only the runs and files that match `query`,
/// ignoring case. A run matches by its mission name, and then all its files are kept. Otherwise
/// only the files whose names match are kept. A blank query keeps everything. While a query is
/// set, each kept run is drawn expanded, and its kept log files show without their Logs row
/// being folded.
pub fn flatten_output_rows_matching(runs: &[RunRecord], query: &str) -> Vec<OutputTreeRow> {
    flatten_matching_keeping(runs, query, |_| false)
}

/// Like [`flatten_output_rows_matching`], but also keeps a run for which `keep` is true, as
/// for a run with a plot whose name matches.
pub(crate) fn flatten_matching_keeping(
    runs: &[RunRecord],
    query: &str,
    keep: impl Fn(&str) -> bool,
) -> Vec<OutputTreeRow> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return flatten_output_rows(runs, &BTreeSet::new());
    }
    let mut rows = Vec::new();
    for run in sorted_runs_newest_first(runs) {
        let run_matches = run.mission_name.to_lowercase().contains(&needle);
        let files: Vec<&RunOutputFile> = run
            .files
            .iter()
            .filter(|file| run_matches || file.name.to_lowercase().contains(&needle))
            .collect();
        if !run_matches && files.is_empty() && !keep(&run.id) {
            continue;
        }
        rows.push(run_row(run, true));
        push_run_files(&mut rows, &run.id, &files, true);
    }
    rows
}

#[cfg(test)]
#[path = "output_model_tests.rs"]
mod tests;
