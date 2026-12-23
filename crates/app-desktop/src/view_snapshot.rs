//! The JSON answer of the view snapshot: what the window holds now.
//!
//! The answer is built from plain facts that the window gathers, so the size limit and
//! the layout can be tested without a window. Values are the window's own numbers.

use app_core::run_plots::PlotSummary;
use engine_protocol::PlotKind;
use serde_json::{Map, Value, json};

use crate::plots::{CoordStat, PlotStats, SeriesStat};

/// Most bytes the snapshot JSON may take. The agent caps a tool answer at 32 KiB and adds
/// a header line, so the JSON keeps a margin below that.
pub(crate) const SNAPSHOT_BUDGET: usize = 30 * 1024;
/// Bytes kept back for the cut notes, so they never push the JSON over the budget.
const NOTES_RESERVE: usize = 512;
/// Most characters kept from one report cell or column name.
const CELL_CHARS: usize = 200;
/// Most columns or cells kept from a report row.
const MAX_CELLS: usize = 64;

/// Which panels are shown, and the open tab.
pub(crate) struct WindowFacts {
    pub(crate) open_view: &'static str,
    pub(crate) left: bool,
    pub(crate) messages: bool,
    pub(crate) agent: bool,
}

/// The run the window shows: its id, its outcome in words, and the detail, such as the
/// solver that did not converge.
pub(crate) struct RunFacts {
    pub(crate) id: Option<String>,
    pub(crate) outcome: String,
    pub(crate) detail: Option<String>,
}

/// One open plot with its latest summary and stats.
pub(crate) struct PlotFacts {
    pub(crate) summary: PlotSummary,
    pub(crate) stats: PlotStats,
}

/// The open report: its name, what kind of content it has, and its last row.
pub(crate) struct ReportFacts {
    /// The run the report file belongs to, so a report of another run is named as such.
    pub(crate) run_id: Option<String>,
    pub(crate) name: Option<String>,
    pub(crate) state: &'static str,
    pub(crate) columns: Vec<String>,
    pub(crate) row_count: Option<usize>,
    pub(crate) last_row: Vec<String>,
    pub(crate) detail: Option<String>,
    /// The notice the viewer shows when the report was cut.
    pub(crate) cut: Option<String>,
}

/// Everything the snapshot shows.
pub(crate) struct SnapshotFacts {
    pub(crate) window: WindowFacts,
    pub(crate) run: RunFacts,
    pub(crate) plots: Vec<PlotFacts>,
    /// Why the plots stopped updating, when the window gave up reading them.
    pub(crate) plots_stale: Option<String>,
    pub(crate) report: Option<ReportFacts>,
}

/// Builds the snapshot value and cuts it to `SNAPSHOT_BUDGET`. Every cut is named in
/// `cut`, so a reader can see what was left out. The value is always valid JSON within
/// the budget: if even the fixed parts do not fit, a short value says so.
pub(crate) fn snapshot_value(facts: &SnapshotFacts) -> Value {
    let mut root = json!({
        "open_view": facts.window.open_view,
        "panels": {
            "left": facts.window.left,
            "messages": facts.window.messages,
            "agent": facts.window.agent,
        },
        "run": run_value(&facts.run),
        "plots_stale": facts.plots_stale.as_deref().map(short),
        "plots": [],
        "report": facts.report.as_ref().map(report_value),
        "cut": [],
    });
    let mut notes = Vec::new();
    if size(&root) + NOTES_RESERVE > SNAPSHOT_BUDGET {
        // Report cells are the only part that grows with the file, so they go first.
        if let Some(report) = root.get_mut("report").and_then(Value::as_object_mut) {
            report.insert("columns".to_owned(), json!([]));
            report.insert("last_row".to_owned(), json!([]));
        }
        notes.push("report cells not shown: over the size limit".to_owned());
    }
    let room = SNAPSHOT_BUDGET.saturating_sub(size(&root) + NOTES_RESERVE);
    let (plots, plot_notes) = fit_plots(&facts.plots, room);
    notes.extend(plot_notes);
    root["plots"] = Value::Array(plots);
    if !notes.is_empty() {
        root["cut"] = json!(notes);
    }
    if size(&root) > SNAPSHOT_BUDGET {
        return json!({
            "open_view": facts.window.open_view,
            "plots": [],
            "cut": ["the whole snapshot is over the size limit and was not shown"],
        });
    }
    root
}

fn run_value(run: &RunFacts) -> Value {
    json!({
        "id": run.id.as_deref().map(short),
        "outcome": short(&run.outcome),
        "detail": run.detail.as_deref().map(short),
    })
}

/// The plot object without its series, and its series values. Series are kept in order.
fn plot_parts(plot: &PlotFacts) -> (Value, Vec<Value>) {
    let summary = &plot.summary;
    let head = json!({
        "id": summary.id,
        "name": summary.name,
        "title": summary.name,
        "kind": kind_name(summary.kind),
        "ended": summary.ended,
        "last_point": summary.last_point,
        "dropped": summary.dropped,
        "host_dropped": summary.host_dropped,
        "names_dropped": summary.names_dropped,
        "dropped_detail": summary.dropped_detail,
        "truncated_frames": plot.stats.truncated_frames,
        "series_not_shown": 0,
        "series": [],
    });
    let series = plot.stats.series.iter().map(series_value).collect();
    (head, series)
}

/// Keeps plots and series in order while they fit in `room` bytes. Each value is sized
/// once. Returns the plots kept, and a note for each kind of cut.
fn fit_plots(plots: &[PlotFacts], mut room: usize) -> (Vec<Value>, Vec<String>) {
    let mut shown = Vec::new();
    for plot in plots {
        let (mut head, series) = plot_parts(plot);
        let head_len = size(&head);
        if head_len > room {
            break;
        }
        room -= head_len;
        let total = series.len();
        let mut kept = Vec::new();
        for item in series {
            let len = size(&item) + 1;
            if len > room {
                break;
            }
            room -= len;
            kept.push(item);
        }
        head["series_not_shown"] = json!(total - kept.len());
        head["series"] = Value::Array(kept);
        shown.push(head);
    }
    let mut notes = Vec::new();
    let plots_dropped = plots.len() - shown.len();
    if plots_dropped > 0 {
        notes.push(format!(
            "{plots_dropped} plot(s) not shown: over the size limit"
        ));
    }
    let plots_with_cut_series = shown.iter().filter(|plot| series_cut(plot) > 0).count();
    if plots_with_cut_series > 0 {
        notes.push(format!(
            "series cut in {plots_with_cut_series} plot(s): over the size limit"
        ));
    }
    (shown, notes)
}

fn kind_name(kind: PlotKind) -> &'static str {
    match kind {
        PlotKind::Xy => "xy",
        PlotKind::OrbitView => "orbit_view",
        PlotKind::GroundTrack => "ground_track",
        PlotKind::DataDisplay => "data_display",
    }
}

fn series_value(series: &SeriesStat) -> Value {
    let mut coords = Map::new();
    for (name, stat) in &series.coords {
        coords.insert((*name).to_owned(), coord_value(stat));
    }
    json!({
        "name": series.name,
        "points": series.points,
        "coords": coords,
    })
}

fn coord_value(stat: &CoordStat) -> Value {
    json!({
        "count": stat.count,
        "missing": stat.missing,
        "first": stat.first,
        "last": stat.last,
        "min": stat.min,
        "max": stat.max,
    })
}

fn report_value(report: &ReportFacts) -> Value {
    let columns: Vec<String> = capped(&report.columns)
        .iter()
        .map(|text| short(text))
        .collect();
    let last_row: Vec<String> = capped(&report.last_row)
        .iter()
        .map(|text| short(text))
        .collect();
    json!({
        "run_id": report.run_id.as_deref().map(short),
        "name": report.name.as_deref().map(short),
        "state": report.state,
        "columns": columns,
        "row_count": report.row_count,
        "last_row": last_row,
        "detail": report.detail.as_deref().map(short),
        "cut": report.cut.as_deref().map(short),
    })
}

/// A cell or name cut to a fixed length, with the cut marked.
pub(crate) fn short(text: &str) -> String {
    if text.chars().count() <= CELL_CHARS {
        return text.to_owned();
    }
    let kept: String = text.chars().take(CELL_CHARS).collect();
    format!("{kept}... (cut)")
}

/// Keeps at most `MAX_CELLS` entries of a list of report cells.
pub(crate) fn capped(cells: &[String]) -> Vec<String> {
    cells.iter().take(MAX_CELLS).cloned().collect()
}

fn size(root: &Value) -> usize {
    root.to_string().len()
}

fn series_cut(plot: &Value) -> u64 {
    plot.get("series_not_shown")
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(plots: Vec<PlotFacts>) -> SnapshotFacts {
        SnapshotFacts {
            window: WindowFacts {
                open_view: "plot",
                left: true,
                messages: true,
                agent: true,
            },
            run: RunFacts {
                id: None,
                outcome: "Idle".to_owned(),
                detail: None,
            },
            plots,
            plots_stale: None,
            report: None,
        }
    }

    /// A quote-heavy text: every character is escaped in JSON, so it grows on the way out.
    fn quotes(count: usize) -> String {
        "\"".repeat(count)
    }

    #[test]
    fn long_run_and_report_text_stays_within_the_budget() {
        let mut facts = facts(vec![plot_with_series(3)]);
        facts.run.detail = Some(quotes(20_000));
        facts.report = Some(ReportFacts {
            run_id: Some(quotes(5_000)),
            name: Some(quotes(5_000)),
            state: "table",
            columns: (0..64).map(|_| quotes(5_000)).collect(),
            row_count: Some(1),
            last_row: (0..64).map(|_| quotes(5_000)).collect(),
            detail: Some(quotes(5_000)),
            cut: Some(quotes(5_000)),
        });
        let value = snapshot_value(&facts);
        let text = value.to_string();
        assert!(
            text.len() <= SNAPSHOT_BUDGET,
            "snapshot was {} bytes",
            text.len()
        );
        assert!(serde_json::from_str::<Value>(&text).is_ok());
        let detail = value["run"]["detail"].as_str().unwrap_or_default();
        assert!(
            detail.ends_with("(cut)"),
            "a long run detail is marked as cut"
        );
        assert!(
            value["cut"]
                .as_array()
                .is_some_and(|notes| !notes.is_empty())
        );
    }

    fn plot_with_series(count: usize) -> PlotFacts {
        let series = (0..count)
            .map(|index| SeriesStat {
                name: format!("Curve {index} with a long name to fill the answer"),
                points: 1,
                coords: vec![(
                    "y",
                    CoordStat {
                        count: 1,
                        first: Some(1.0),
                        last: Some(1.0),
                        min: Some(1.0),
                        max: Some(1.0),
                        missing: 0,
                    },
                )],
            })
            .collect();
        PlotFacts {
            summary: PlotSummary {
                id: 1,
                name: "Big".to_owned(),
                kind: PlotKind::Xy,
                curves: Vec::new(),
                objects: Vec::new(),
                x_axis: "Time".to_owned(),
                y_axis: "Value".to_owned(),
                ended: false,
                dropped: 0,
                names_dropped: 0,
                host_dropped: 0,
                last_point: 0,
                satellites: 0,
                max_rows: 0,
                max_cols: 0,
                central_body: None,
                view: None,
                dropped_detail: 0,
            },
            stats: PlotStats {
                series,
                truncated_frames: 0,
            },
        }
    }

    #[test]
    fn a_large_snapshot_is_cut_to_the_budget_and_says_so() {
        let value = snapshot_value(&facts(vec![plot_with_series(4000)]));
        assert!(value.to_string().len() <= SNAPSHOT_BUDGET);
        let plot = &value["plots"][0];
        assert!(plot["series_not_shown"].as_u64().unwrap_or(0) > 0);
        assert!(plot["series"].as_array().is_some_and(|s| !s.is_empty()));
        assert!(
            value["cut"]
                .as_array()
                .is_some_and(|notes| !notes.is_empty())
        );
    }

    #[test]
    fn a_small_snapshot_is_whole() {
        let value = snapshot_value(&facts(vec![plot_with_series(2)]));
        assert_eq!(value["plots"][0]["series_not_shown"], 0);
        assert_eq!(
            value["plots"][0]["series"].as_array().map(Vec::len),
            Some(2)
        );
        assert!(value["cut"].as_array().is_some_and(Vec::is_empty));
    }
}
