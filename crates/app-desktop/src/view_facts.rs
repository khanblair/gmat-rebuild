//! Reads the facts the view snapshot shows from the window's run and report state.
//! Each helper is a plain read, so the snapshot layout stays in `view_snapshot`.

use ui::components::{ParsedReport, ReportViewer, ReportViewerState, RunPhase};

use crate::view_snapshot::ReportFacts;

/// The run phase in words. An ended run gives its outcome label.
pub(crate) fn phase_words(phase: &RunPhase) -> String {
    match phase {
        RunPhase::Idle => "Idle".to_owned(),
        RunPhase::Queued => "Queued".to_owned(),
        RunPhase::Loading => "Loading".to_owned(),
        RunPhase::Running => "Running".to_owned(),
        RunPhase::Paused => "Paused".to_owned(),
        RunPhase::Stopping => "Stopping".to_owned(),
        RunPhase::Ended(outcome) => outcome.label().to_owned(),
    }
}

/// What the snapshot shows of an open report viewer. `run_id` is the run the report file
/// belongs to, as the window recorded it when it opened the report.
pub(crate) fn report_facts(viewer: &ReportViewer, run_id: Option<String>) -> ReportFacts {
    let mut facts = ReportFacts {
        run_id,
        name: None,
        state: "empty",
        columns: Vec::new(),
        row_count: None,
        last_row: Vec::new(),
        detail: None,
        cut: viewer.cut_notice().map(str::to_owned),
    };
    match viewer.state() {
        ReportViewerState::Loading { name } => {
            facts.name = name.clone();
            facts.state = "loading";
        }
        ReportViewerState::Filled { name, report } => {
            facts.name = name.clone();
            fill_parsed(&mut facts, report);
        }
        ReportViewerState::TooLarge {
            name,
            byte_len,
            row_count,
            ..
        } => {
            facts.name = name.clone();
            facts.state = "too large";
            facts.row_count = *row_count;
            facts.detail = Some(format!("{byte_len} bytes, not shown"));
        }
        ReportViewerState::Missing { name, detail } => {
            facts.name = name.clone();
            facts.state = "missing";
            facts.detail = detail.clone();
        }
    }
    facts
}

fn fill_parsed(facts: &mut ReportFacts, report: &ParsedReport) {
    match report {
        ParsedReport::Table(table) => {
            facts.state = "table";
            facts.columns = table.headers.clone();
            facts.row_count = Some(table.rows.len());
            facts.last_row = table.rows.last().cloned().unwrap_or_default();
        }
        ParsedReport::PlainLines(lines) => {
            facts.state = "lines";
            facts.row_count = Some(lines.len());
            facts.last_row = lines.last().cloned().into_iter().collect();
        }
        ParsedReport::Empty => {
            facts.state = "empty";
            facts.row_count = Some(0);
        }
        ParsedReport::TooLarge {
            byte_len,
            row_count,
            ..
        } => {
            facts.state = "too large";
            facts.row_count = *row_count;
            facts.detail = Some(format!("{byte_len} bytes, not shown"));
        }
    }
}
