//! Blocking reads of run records and report files for the output tree.
//! Every function here runs on a background thread, never on the interface thread.

use std::collections::BTreeMap;

use crate::run_controller::read_progress_once;
use app_core::actions::{ActionOutput, ActionSession};
use app_core::runs::RunOutcome as CoreOutcome;
use engine_protocol::PlotKind;
use serde_json::json;
use ui::components::{
    MAX_REPORT_BYTES, RunOutcome, RunOutputFile, RunOutputFileKind, RunPlot, RunPlotKind, RunRecord,
};

use crate::run_config::map_outcome;

/// Bytes asked for in one `results.read` call (below the app-core page limit).
const READ_PAGE_BYTES: u64 = 128 * 1024;

/// A report file's text, with `cut` set when the file was longer than the viewer limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReportText {
    pub(crate) text: String,
    pub(crate) cut: bool,
}

/// Lists the open mission's runs, newest first, with the files each run wrote.
pub(crate) fn load_run_listing(session: &ActionSession) -> Result<Vec<RunRecord>, String> {
    let listing = match session.run_as_user("run.list", json!({})) {
        Ok(ActionOutput::RunList(listing)) => listing,
        Ok(other) => return Err(format!("Unexpected run list output: {other:?}")),
        Err(err) => return Err(format!("Could not list runs: {err}.")),
    };
    let mut records = Vec::with_capacity(listing.runs.len());
    for run in listing.runs {
        let files = run_files(session, &run.id)?;
        records.push(RunRecord {
            id: run.id,
            mission_name: run.mission,
            started_at: run.started,
            outcome: run_outcome(run.live, run.outcome),
            reason: None,
            files,
        });
    }
    Ok(records)
}

/// For each run with solver data, how far its goals were from their targets at each kept
/// iteration: the largest miss of the last solver. A run whose progress cannot be read has no
/// line.
pub(crate) fn load_sparklines(
    session: &ActionSession,
    runs: &[RunRecord],
) -> BTreeMap<String, Vec<f64>> {
    runs.iter()
        .filter_map(|run| {
            let progress = read_progress_once(session, &run.id).ok()?;
            let solver = progress.solvers.last()?;
            let misses: Vec<f64> = solver
                .frames
                .iter()
                .filter_map(|frame| {
                    let misses = frame.goals.iter();
                    misses
                        .map(|goal| (goal.achieved - goal.desired).abs())
                        .reduce(f64::max)
                })
                .collect();
            (!misses.is_empty()).then(|| (run.id.clone(), misses))
        })
        .collect()
}

/// The plots of each run whose plot data the app still holds.
fn load_plot_rows(session: &ActionSession, runs: &[RunRecord]) -> BTreeMap<String, Vec<RunPlot>> {
    runs.iter()
        .filter_map(|run| {
            let plots: Vec<RunPlot> = session
                .run_plots(&run.id)
                .ok()?
                .plots
                .into_iter()
                .map(|plot| RunPlot {
                    name: plot.name,
                    kind: match plot.kind {
                        PlotKind::OrbitView => RunPlotKind::Orbit,
                        PlotKind::Xy => RunPlotKind::Xy,
                        PlotKind::GroundTrack => RunPlotKind::GroundTrack,
                        PlotKind::DataDisplay => RunPlotKind::Display,
                    },
                })
                .collect();
            (!plots.is_empty()).then(|| (run.id.clone(), plots))
        })
        .collect()
}

/// The runs of the listing, or why it failed, the sparkline of each run that has one and the
/// plots of each run that has them.
type Listing = (
    Result<Vec<RunRecord>, String>,
    BTreeMap<String, Vec<f64>>,
    BTreeMap<String, Vec<RunPlot>>,
);

/// Reads the run listing and then the solver data and plots of its runs.
pub(crate) fn list_with_lines(session: &ActionSession) -> Listing {
    let result = load_run_listing(session);
    let lines = result
        .as_ref()
        .map(|runs| load_sparklines(session, runs))
        .unwrap_or_default();
    let plots = result
        .as_ref()
        .map(|runs| load_plot_rows(session, runs))
        .unwrap_or_default();
    (result, lines, plots)
}

/// Reads up to `MAX_REPORT_BYTES` of a run's report file, one page at a time.
pub(crate) fn read_report_text(
    session: &ActionSession,
    run_id: &str,
    path: &str,
) -> Result<ReportText, String> {
    let cap = MAX_REPORT_BYTES as u64;
    let mut text = String::new();
    let mut offset = 0_u64;
    loop {
        let limit = (cap - offset).min(READ_PAGE_BYTES) as usize;
        let args = json!({ "run_id": run_id, "path": path, "offset": offset, "limit": limit });
        let page = match session.run_as_user("results.read", args) {
            Ok(ActionOutput::ResultsRead(page)) => page,
            Ok(other) => return Err(format!("Unexpected report output: {other:?}")),
            Err(err) => return Err(format!("Could not read {path}: {err}.")),
        };
        text.push_str(&page.text);
        match page.next_offset {
            Some(next) if next > offset => {
                if next >= cap {
                    return Ok(ReportText { text, cut: true });
                }
                offset = next;
            }
            _ => return Ok(ReportText { text, cut: false }),
        }
    }
}

fn run_files(session: &ActionSession, run_id: &str) -> Result<Vec<RunOutputFile>, String> {
    let listing = match session.run_as_user("results.list", json!({ "run_id": run_id })) {
        Ok(ActionOutput::ResultsList(listing)) => listing,
        Ok(other) => return Err(format!("Unexpected results output: {other:?}")),
        Err(err) => return Err(format!("Could not list files for run {run_id}: {err}.")),
    };
    Ok(listing
        .files
        .into_iter()
        .map(|file| RunOutputFile {
            kind: file_kind(&file.path),
            name: display_name(&file.path).to_owned(),
            id: file.path,
        })
        .collect())
}

/// A run that is still going is never shown as a success or as an error.
fn run_outcome(live: bool, outcome: Option<CoreOutcome>) -> RunOutcome {
    if live {
        RunOutcome::Unverified
    } else {
        map_outcome(outcome)
    }
}

/// The name shown for a file: its path without the run's `output/` folder prefix.
fn display_name(path: &str) -> &str {
    path.strip_prefix("output/").unwrap_or(path)
}

/// The kind of a run's output file. Engine logs are `.log` files and files named `GmatLog...`.
pub(crate) fn file_kind(path: &str) -> RunOutputFileKind {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    let extension = name.rsplit('.').next().unwrap_or("");
    if extension == "log" || name.starts_with("gmatlog") {
        return RunOutputFileKind::Log;
    }
    // The engine's copy of its startup settings is text, but no report of the mission.
    if name.starts_with("gmat_startup_file") {
        return RunOutputFileKind::Other;
    }
    match extension {
        "txt" | "report" | "csv" => RunOutputFileKind::Report,
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "svg" => RunOutputFileKind::Plot,
        _ => RunOutputFileKind::Other,
    }
}
