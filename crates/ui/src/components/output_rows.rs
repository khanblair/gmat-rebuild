//! Pure rendering helpers for `OutputTree` rows and feedback states. Rows use the sidebar's
//! shared row look.

use gpui_kit::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    component::{ActiveTheme as _, v_flex},
    div,
};

use crate::{
    components::{
        outline_row::{RowParts, outline_empty_line, outline_row_content},
        output_model::{OutputTreeRow, RunOutputFileKind, RunPlot, RunPlotKind},
        output_time::display_started_at,
        sparkline::miss_sparkline,
    },
    icons::Glyph,
};

/// Space left of a run, of what a run holds, and of a log file under its Logs row.
const RUN_PAD: f32 = 6.0;
const FILE_PAD: f32 = 34.0;
const LOG_PAD: f32 = 50.0;

/// What a run row shows besides what the run's row data holds.
pub(crate) struct RunRowExtra<'a> {
    /// The run's number, counting from 1 for the oldest.
    pub number: Option<usize>,
    /// The open mission. A run of another mission names it.
    pub mission: Option<&'a str>,
    /// The solver's miss after each iteration.
    pub misses: Option<&'a [f64]>,
    pub query: &'a str,
}

/// Content of a run row: chevron, outcome icon, run name, start time and the solver's line. A
/// run with a reason shows it on a second line.
pub(crate) fn render_run_row_content(
    row: &OutputTreeRow,
    extra: &RunRowExtra<'_>,
    cx: &App,
) -> AnyElement {
    let OutputTreeRow::Run {
        mission_name,
        started_at,
        outcome,
        reason,
        expanded,
        ..
    } = row
    else {
        return div().into_any_element();
    };
    let theme = cx.theme();
    let color = outcome.color(theme);
    let name = extra
        .number
        .map_or_else(|| mission_name.clone(), |number| format!("Run {number}"));
    let other = extra
        .mission
        .is_some_and(|mission| mission != mission_name && extra.number.is_some());
    let name = if other {
        format!("{name}, {mission_name}")
    } else {
        name
    };
    let mut parts = RowParts::new(RUN_PAD, name);
    parts.chevron = Some(*expanded);
    parts.glyph = Some((outcome.glyph(), Some(color)));
    parts.meta = Some(display_started_at(started_at).into());
    parts.query = extra.query.to_owned();
    parts.trailing = extra.misses.map(|misses| {
        miss_sparkline(misses.to_vec(), 34.0, 12.0, 1.4, theme.chart_1).into_any_element()
    });
    let line = outline_row_content(parts, cx);
    match reason {
        Some(detail) => v_flex()
            .w_full()
            .min_w_0()
            .child(line)
            .child(outline_empty_line(detail.clone(), cx).text_color(color))
            .into_any_element(),
        None => line.into_any_element(),
    }
}

/// Content of a run's Logs row: the disclosure arrow and the count of log files.
pub(crate) fn render_logs_row_content(count: usize, expanded: bool, cx: &App) -> AnyElement {
    let mut parts = RowParts::new(FILE_PAD, format!("Logs ({count})"));
    parts.chevron = Some(expanded);
    parts.gutter_chevron = true;
    parts.glyph = Some((Glyph::List, None));
    outline_row_content(parts, cx).into_any_element()
}

pub(crate) fn render_file_row_content(
    name: String,
    kind: RunOutputFileKind,
    query: &str,
    cx: &App,
) -> AnyElement {
    // A log file sits one step further in, under its Logs row.
    let pad = if kind == RunOutputFileKind::Log {
        LOG_PAD
    } else {
        FILE_PAD
    };
    let glyph = if kind == RunOutputFileKind::Plot {
        Glyph::Plot
    } else {
        Glyph::File
    };
    let mut parts = RowParts::new(pad, name);
    parts.glyph = Some((glyph, None));
    parts.query = query.to_owned();
    outline_row_content(parts, cx).into_any_element()
}

/// Content of the row that opens one of a run's plots.
pub(crate) fn render_plot_row_content(plot: RunPlot, query: &str, cx: &App) -> AnyElement {
    let glyph = match plot.kind {
        RunPlotKind::Orbit => Glyph::Orbit,
        RunPlotKind::Xy => Glyph::Plot,
        RunPlotKind::GroundTrack => Glyph::Map,
        RunPlotKind::Display => Glyph::List,
    };
    let mut parts = RowParts::new(FILE_PAD, plot.name);
    parts.glyph = Some((glyph, None));
    parts.query = query.to_owned();
    outline_row_content(parts, cx).into_any_element()
}

/// Content of the row that opens a run's record.
pub(crate) fn render_record_row_content(cx: &App) -> AnyElement {
    let mut parts = RowParts::new(FILE_PAD, "Run record");
    parts.glyph = Some((Glyph::Record, None));
    outline_row_content(parts, cx).into_any_element()
}

pub(crate) fn render_empty_state(cx: &App) -> impl IntoElement {
    div()
        .id("output-tree-empty")
        .test_support()
        .aria_label("No runs yet")
        .w_full()
        .child(outline_empty_line("No runs yet. Press Run.", cx))
}

pub(crate) fn render_loading_state(cx: &App) -> impl IntoElement {
    div()
        .id("output-tree-loading")
        .test_support()
        .aria_label("Loading runs")
        .w_full()
        .child(outline_empty_line("Loading runs", cx))
}

pub(crate) fn render_error_state(message: String, cx: &App) -> impl IntoElement {
    div()
        .id("output-tree-error")
        .test_support()
        .aria_label(format!("Could not load runs: {message}"))
        .w_full()
        .child(
            outline_empty_line(format!("Could not load runs. {message}"), cx)
                .text_color(cx.theme().danger),
        )
}
