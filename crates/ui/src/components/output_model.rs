//! Plain data model, sorting, and row flattening for `OutputTree`.

use std::collections::BTreeSet;

use gpui_kit::{Hsla, assets::IconName as LucideIcon, component::Theme};

use crate::tokens::ROW_HEIGHT;

pub(crate) const RUN_ROW_HEIGHT: f32 = 40.0;
pub(crate) const RUN_ROW_WITH_REASON_HEIGHT: f32 = 56.0;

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
            Self::Completed => "Completed",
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
    Other,
}

impl RunOutputFileKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Report => "Report",
            Self::Plot => "Plot",
            Self::Other => "File",
        }
    }

    pub fn icon(self) -> LucideIcon {
        match self {
            Self::Report | Self::Other => LucideIcon::FileText,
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
    File { run_id: String, file_id: String },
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
    OpenFile { run_id: String, file_id: String },
    ToggleRun { run_id: String },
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
    File {
        run_id: String,
        file_id: String,
        name: String,
        kind: RunOutputFileKind,
    },
}

impl OutputTreeRow {
    pub(crate) fn height_px(&self) -> f32 {
        match self {
            Self::Run {
                reason: Some(_), ..
            } => RUN_ROW_WITH_REASON_HEIGHT,
            Self::Run { reason: None, .. } => RUN_ROW_HEIGHT,
            Self::File { .. } => ROW_HEIGHT,
        }
    }

    pub(crate) fn selection(&self) -> OutputSelection {
        match self {
            Self::Run { run_id, .. } => OutputSelection::Run {
                run_id: run_id.clone(),
            },
            Self::File {
                run_id, file_id, ..
            } => OutputSelection::File {
                run_id: run_id.clone(),
                file_id: file_id.clone(),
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
            Self::File { name, kind, .. } => format!("{}: {name}", kind.label()),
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

/// Flattens runs (newest first) and their expanded files into visible tree rows.
pub fn flatten_output_rows(runs: &[RunRecord], expanded: &BTreeSet<String>) -> Vec<OutputTreeRow> {
    let mut rows = Vec::new();
    for run in sorted_runs_newest_first(runs) {
        let is_expanded = expanded.contains(&run.id);
        let reason = run
            .reason
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned);
        rows.push(OutputTreeRow::Run {
            run_id: run.id.clone(),
            mission_name: run.mission_name.clone(),
            started_at: run.started_at.clone(),
            outcome: run.outcome,
            reason,
            file_count: run.files.len(),
            expanded: is_expanded,
        });
        if is_expanded {
            for file in &run.files {
                rows.push(OutputTreeRow::File {
                    run_id: run.id.clone(),
                    file_id: file.id.clone(),
                    name: file.name.clone(),
                    kind: file.kind,
                });
            }
        }
    }
    rows
}

/// Flattens like [`flatten_output_rows`], but keeps only the runs and files that match `query`,
/// ignoring case. A run matches by its mission name, and then all its files are kept. Otherwise
/// only the files whose names match are kept. A blank query keeps everything. While a query is
/// set, each kept run is drawn expanded, so its matching files show.
pub fn flatten_output_rows_matching(runs: &[RunRecord], query: &str) -> Vec<OutputTreeRow> {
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
        if !run_matches && files.is_empty() {
            continue;
        }
        let reason = run
            .reason
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned);
        rows.push(OutputTreeRow::Run {
            run_id: run.id.clone(),
            mission_name: run.mission_name.clone(),
            started_at: run.started_at.clone(),
            outcome: run.outcome,
            reason,
            file_count: run.files.len(),
            expanded: true,
        });
        for file in files {
            rows.push(OutputTreeRow::File {
                run_id: run.id.clone(),
                file_id: file.id.clone(),
                name: file.name.clone(),
                kind: file.kind,
            });
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_runs() -> Vec<RunRecord> {
        vec![
            RunRecord {
                id: "run-1".to_owned(),
                mission_name: "Hohmann.script".to_owned(),
                started_at: "2026-12-22T10:00:00Z".to_owned(),
                outcome: RunOutcome::Completed,
                reason: None,
                files: vec![RunOutputFile {
                    id: "f1".to_owned(),
                    name: "ReportFile1.txt".to_owned(),
                    kind: RunOutputFileKind::Report,
                }],
            },
            RunRecord {
                id: "run-2".to_owned(),
                mission_name: "Target.script".to_owned(),
                started_at: "2026-12-22T12:00:00Z".to_owned(),
                outcome: RunOutcome::NotConverged,
                reason: Some("Apogee off by 120 km".to_owned()),
                files: vec![
                    RunOutputFile {
                        id: "f2".to_owned(),
                        name: "OrbitPlot".to_owned(),
                        kind: RunOutputFileKind::Plot,
                    },
                    RunOutputFile {
                        id: "f3".to_owned(),
                        name: "Summary.txt".to_owned(),
                        kind: RunOutputFileKind::Report,
                    },
                ],
            },
        ]
    }

    #[test]
    fn only_completed_outcome_is_success() {
        for outcome in RunOutcome::ALL {
            if *outcome == RunOutcome::Completed {
                assert!(outcome.is_success());
                assert_eq!(outcome.icon(), LucideIcon::CircleCheck);
            } else {
                assert!(
                    !outcome.is_success(),
                    "{outcome:?} must not look like success"
                );
                assert_ne!(outcome.icon(), LucideIcon::CircleCheck);
            }
            assert!(!outcome.label().is_empty());
        }
    }

    #[test]
    fn runs_are_sorted_newest_first() {
        let runs = sample_runs();
        let sorted = sorted_runs_newest_first(&runs);
        assert_eq!(sorted[0].id, "run-2");
        assert_eq!(sorted[1].id, "run-1");
    }

    #[test]
    fn flatten_respects_expanded_state_and_reason() {
        let runs = sample_runs();
        let mut expanded = BTreeSet::new();
        expanded.insert("run-2".to_owned());

        let rows = flatten_output_rows(&runs, &expanded);
        assert_eq!(rows.len(), 4);
        assert!(matches!(
            &rows[0],
            OutputTreeRow::Run {
                run_id,
                reason: Some(reason),
                expanded: true,
                ..
            } if run_id == "run-2" && reason == "Apogee off by 120 km"
        ));
        assert!(matches!(
            &rows[1],
            OutputTreeRow::File { file_id, .. } if file_id == "f2"
        ));
        assert!(matches!(
            &rows[2],
            OutputTreeRow::File { file_id, .. } if file_id == "f3"
        ));
        assert!(matches!(
            &rows[3],
            OutputTreeRow::Run {
                run_id,
                reason: None,
                expanded: false,
                ..
            } if run_id == "run-1"
        ));
    }

    #[test]
    fn query_keeps_matching_runs_and_files_and_expands_them() {
        let runs = sample_runs();
        let none = BTreeSet::new();
        let by_file = flatten_output_rows_matching(&runs, "orbitplot");
        assert_eq!(by_file.len(), 2, "run-2 and its matching plot only");
        assert!(
            matches!(&by_file[0], OutputTreeRow::Run { run_id, expanded: true, .. } if run_id == "run-2")
        );
        assert!(matches!(&by_file[1], OutputTreeRow::File { name, .. } if name == "OrbitPlot"));
        let by_run = flatten_output_rows_matching(&runs, "TARGET");
        assert_eq!(
            by_run.len(),
            3,
            "a run that matches by name keeps all its files"
        );
        assert!(flatten_output_rows_matching(&runs, "nothing-here").is_empty());
        assert_eq!(
            flatten_output_rows_matching(&runs, "  ").len(),
            flatten_output_rows(&runs, &none).len(),
            "a blank query changes nothing"
        );
    }

    #[test]
    fn blank_reason_is_dropped() {
        let mut runs = sample_runs();
        runs[0].reason = Some("   ".to_owned());
        let rows = flatten_output_rows(&runs, &BTreeSet::new());
        assert!(matches!(
            &rows[1],
            OutputTreeRow::Run { run_id, reason: None, .. } if run_id == "run-1"
        ));
    }
}
