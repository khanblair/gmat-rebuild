//! Data table delegate and view state model for `ReportViewer`.

use gpui_kit::{
    App, Context, Edges, IntoElement, ParentElement, SharedString, Styled, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _,
        table::{Column, TableDelegate, TableState},
    },
    div, px,
};

use crate::{
    components::{
        panel_placeholder,
        report_parser::{ParsedReport, ReportLimitReason, ReportTable, parse_report},
    },
    tokens::{SPACE_3, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE},
};

const MONO_CHAR_WIDTH_PX: f32 = 8.0;
const MIN_COLUMN_WIDTH_PX: f32 = 72.0;
const MAX_COLUMN_WIDTH_PX: f32 = 640.0;
const COLUMN_HORIZONTAL_PADDING_PX: f32 = 20.0;

/// Data state displayed by `ReportViewer`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportViewerState {
    Loading {
        name: Option<String>,
    },
    Filled {
        name: Option<String>,
        report: ParsedReport,
    },
    TooLarge {
        name: Option<String>,
        byte_len: usize,
        row_count: Option<usize>,
        reason: ReportLimitReason,
    },
    Missing {
        name: Option<String>,
        detail: Option<String>,
    },
}

impl ReportViewerState {
    /// Builds viewer state by parsing raw report text with enforced size limits.
    pub fn from_raw_text(name: Option<String>, content: &str) -> Self {
        match parse_report(content) {
            ParsedReport::TooLarge {
                byte_len,
                row_count,
                reason,
            } => Self::TooLarge {
                name,
                byte_len,
                row_count,
                reason,
            },
            report => Self::Filled { name, report },
        }
    }
}

/// Computes a pixel width for a monospace column from its maximum character count.
pub fn column_width_px(max_chars: usize) -> f32 {
    let raw = max_chars as f32 * MONO_CHAR_WIDTH_PX + COLUMN_HORIZONTAL_PADDING_PX;
    raw.clamp(MIN_COLUMN_WIDTH_PX, MAX_COLUMN_WIDTH_PX)
}

/// Virtualized `DataTable` delegate for a parsed GMAT report.
pub struct ReportTableDelegate {
    headers: Vec<SharedString>,
    rows: Vec<Vec<SharedString>>,
    column_widths: Vec<f32>,
}

impl ReportTableDelegate {
    pub(crate) fn from_table(table: &ReportTable) -> Self {
        let headers = table
            .headers
            .iter()
            .cloned()
            .map(SharedString::from)
            .collect();
        let rows = table
            .rows
            .iter()
            .map(|row| row.iter().cloned().map(SharedString::from).collect())
            .collect();
        let column_widths = table
            .column_chars
            .iter()
            .copied()
            .map(column_width_px)
            .collect();
        Self {
            headers,
            rows,
            column_widths,
        }
    }
}

impl TableDelegate for ReportTableDelegate {
    fn columns_count(&self, _: &App) -> usize {
        self.headers.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        let name = self.headers.get(col_ix).cloned().unwrap_or_default();
        let width = self
            .column_widths
            .get(col_ix)
            .copied()
            .unwrap_or(MIN_COLUMN_WIDTH_PX);
        Column::new(format!("col-{col_ix}"), name)
            .width(px(width))
            .min_width(px(MIN_COLUMN_WIDTH_PX))
            .max_width(px(MAX_COLUMN_WIDTH_PX))
            .paddings(Edges {
                top: px(2.0),
                bottom: px(2.0),
                left: px(SPACE_3),
                right: px(SPACE_3),
            })
            .resizable(true)
            .movable(false)
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let name = self.headers.get(col_ix).cloned().unwrap_or_default();
        div()
            .w_full()
            .h_full()
            .flex()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .font_family(theme.mono_font_family.clone())
            .text_size(px(TYPE_LABEL_SIZE))
            .text_color(theme.muted_foreground)
            .child(name)
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let value = self
            .rows
            .get(row_ix)
            .and_then(|row| row.get(col_ix))
            .cloned()
            .unwrap_or_default();
        div()
            .size_full()
            .flex()
            .items_center()
            .overflow_hidden()
            .whitespace_nowrap()
            .font_family(theme.mono_font_family.clone())
            .text_size(px(TYPE_DENSE_SIZE))
            .text_color(theme.foreground)
            .child(value)
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        panel_placeholder(
            LucideIcon::Table,
            "No data rows",
            "This report has a header line and no data rows.",
            cx,
        )
    }

    fn cell_text(&self, row_ix: usize, col_ix: usize, _: &App) -> String {
        self.rows
            .get(row_ix)
            .and_then(|row| row.get(col_ix))
            .map(|value| value.to_string())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::report_parser::MAX_REPORT_BYTES;

    #[test]
    fn column_width_clamps_to_bounds() {
        assert_eq!(column_width_px(0), MIN_COLUMN_WIDTH_PX);
        assert_eq!(column_width_px(1), MIN_COLUMN_WIDTH_PX);
        assert_eq!(
            column_width_px(24),
            24.0 * MONO_CHAR_WIDTH_PX + COLUMN_HORIZONTAL_PADDING_PX
        );
        assert_eq!(column_width_px(200), MAX_COLUMN_WIDTH_PX);
    }

    #[test]
    fn from_raw_text_maps_too_large_state() {
        let huge = "x".repeat(MAX_REPORT_BYTES + 1);
        let state = ReportViewerState::from_raw_text(Some("big.txt".to_owned()), &huge);
        assert!(matches!(
            state,
            ReportViewerState::TooLarge {
                name: Some(ref name),
                reason: ReportLimitReason::Bytes,
                ..
            } if name == "big.txt"
        ));
    }

    #[test]
    fn from_raw_text_maps_filled_sample() {
        let sample = "A  B\n1  2\n";
        let state = ReportViewerState::from_raw_text(Some("sample.txt".to_owned()), sample);
        assert!(matches!(
            state,
            ReportViewerState::Filled {
                name: Some(ref name),
                report: ParsedReport::Table(_),
            } if name == "sample.txt"
        ));
    }
}
