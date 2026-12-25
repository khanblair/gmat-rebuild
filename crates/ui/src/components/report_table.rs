//! Data table delegate and view state model for `ReportViewer`.

use gpui_kit::{
    App, Context, Edges, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _,
        table::{Column, TableDelegate, TableState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use crate::{
    components::{
        panel_placeholder,
        report_parser::{ParsedReport, ReportLimitReason, ReportTable, parse_report},
    },
    tokens::{SPACE_3, TYPE_DENSE_SIZE},
};

const MONO_CHAR_WIDTH_PX: f32 = 8.0;
const MIN_COLUMN_WIDTH_PX: f32 = 72.0;
const MAX_COLUMN_WIDTH_PX: f32 = 640.0;
const COLUMN_HORIZONTAL_PADDING_PX: f32 = 20.0;
const HEADER_TEXT_SIZE: f32 = 11.0;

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

/// The unit of a report column, known from the last part of a parameter's name. A name with no
/// object, such as a user variable, has none.
fn column_unit(name: &str) -> Option<&'static str> {
    let (_, parameter) = name.rsplit_once('.')?;
    match parameter {
        "X" | "Y" | "Z" | "SMA" | "RMAG" | "RadApo" | "RadPer" | "Altitude" => Some("km"),
        "VX" | "VY" | "VZ" | "VMAG" => Some("km/s"),
        "INC" | "RAAN" | "AOP" | "TA" | "Latitude" | "Longitude" => Some("deg"),
        "ElapsedSecs" => Some("s"),
        "ElapsedDays" => Some("days"),
        "DryMass" | "TotalMass" => Some("kg"),
        _ => None,
    }
}

/// A column's name as the header shows it, with its unit. The cells stay as GMAT wrote them.
fn titled(name: &str) -> String {
    match column_unit(name) {
        Some(unit) => format!("{name} ({unit})"),
        None => name.to_owned(),
    }
}

fn unclamped_width_px(max_chars: usize) -> f32 {
    max_chars as f32 * MONO_CHAR_WIDTH_PX + COLUMN_HORIZONTAL_PADDING_PX
}

/// Computes a pixel width for a monospace column from its maximum character count.
pub fn column_width_px(max_chars: usize) -> f32 {
    let raw = unclamped_width_px(max_chars);
    raw.clamp(MIN_COLUMN_WIDTH_PX, MAX_COLUMN_WIDTH_PX)
}

/// Virtualized `DataTable` delegate for a parsed GMAT report.
pub struct ReportTableDelegate {
    headers: Vec<SharedString>,
    rows: Vec<Vec<SharedString>>,
    column_widths: Vec<f32>,
    /// The widths before they are stretched to the viewer.
    natural_widths: Vec<f32>,
    /// True for a column whose longest cell does not fit its widest natural width.
    cut: Vec<bool>,
    /// True for a column whose cells are all numbers; it is aligned to the right.
    numeric: Vec<bool>,
}

impl ReportTableDelegate {
    pub(crate) fn from_table(table: &ReportTable) -> Self {
        let headers: Vec<String> = table.headers.iter().map(|name| titled(name)).collect();
        let numeric = (0..table.headers.len())
            .map(|col| numeric_column(table, col))
            .collect();
        let rows = table
            .rows
            .iter()
            .map(|row| row.iter().cloned().map(SharedString::from).collect())
            .collect();
        // A unit can make a header the longest text of its column.
        let chars: Vec<usize> = table
            .column_chars
            .iter()
            .zip(&headers)
            .map(|(&cells, name)| cells.max(name.chars().count()))
            .collect();
        let column_widths: Vec<f32> = chars.iter().copied().map(column_width_px).collect();
        let cut = chars
            .iter()
            .map(|&chars| unclamped_width_px(chars) > MAX_COLUMN_WIDTH_PX)
            .collect();
        let headers = headers.into_iter().map(SharedString::from).collect();
        Self {
            headers,
            rows,
            natural_widths: column_widths.clone(),
            column_widths,
            cut,
            numeric,
        }
    }

    /// Stretches the columns, each by its share, to take `available` pixels. Columns that are
    /// wider than that together keep their widths and scroll. Returns true if a width changed.
    pub(crate) fn fill(&mut self, available: f32) -> bool {
        let total: f32 = self.natural_widths.iter().sum();
        let scale = if total > 0.0 {
            (available / total).max(1.0)
        } else {
            1.0
        };
        let widths: Vec<f32> = self
            .natural_widths
            .iter()
            .map(|width| (width * scale).floor())
            .collect();
        let changed = widths != self.column_widths;
        self.column_widths = widths;
        changed
    }

    fn is_numeric(&self, col_ix: usize) -> bool {
        self.numeric.get(col_ix).copied().unwrap_or(false)
    }
}

/// True when the column has a cell and every cell in it is a number.
fn numeric_column(table: &ReportTable, col: usize) -> bool {
    let mut cells = table.rows.iter().filter_map(|row| row.get(col)).peekable();
    cells.peek().is_some() && cells.all(|cell| cell.parse::<f64>().is_ok())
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
        let column = Column::new(format!("col-{col_ix}"), name)
            .width(px(width))
            .min_width(px(MIN_COLUMN_WIDTH_PX))
            .max_width(px(width.max(MAX_COLUMN_WIDTH_PX)))
            .paddings(Edges {
                top: px(2.0),
                bottom: px(2.0),
                left: px(SPACE_3),
                right: px(SPACE_3),
            })
            // A column can be dragged wider only when it cuts its text. The others show all
            // of it, so the header has no divider lines.
            .resizable(self.cut.get(col_ix).copied().unwrap_or(false))
            .movable(false);
        if self.is_numeric(col_ix) {
            column.text_right()
        } else {
            column
        }
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let name = self.headers.get(col_ix).cloned().unwrap_or_default();
        let numeric = self.is_numeric(col_ix);
        div()
            .w_full()
            .h_full()
            .flex()
            .items_center()
            .when(numeric, |this| this.justify_end())
            .overflow_hidden()
            .whitespace_nowrap()
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(HEADER_TEXT_SIZE))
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
            .when(self.is_numeric(col_ix), |this| this.justify_end())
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
    fn known_parameters_get_their_unit_in_the_header() {
        assert_eq!(titled("Sat.Earth.RMAG"), "Sat.Earth.RMAG (km)");
        assert_eq!(titled("Sat.ElapsedDays"), "Sat.ElapsedDays (days)");
        assert_eq!(titled("Sat.ECC"), "Sat.ECC");
        assert_eq!(titled("X"), "X");
    }

    #[test]
    fn columns_stretch_to_the_viewer_and_never_shrink() {
        let ParsedReport::Table(table) = parse_report("A  B\n1  2\n") else {
            panic!("expected a table");
        };
        let mut delegate = ReportTableDelegate::from_table(&table);
        let natural = delegate.column_widths.clone();

        assert!(delegate.fill(600.0));
        assert_eq!(delegate.column_widths.iter().sum::<f32>(), 600.0);

        delegate.fill(10.0);
        assert_eq!(delegate.column_widths, natural);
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
