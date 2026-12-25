//! Virtualized report viewer backed by `gpui-kit`'s `DataTable` and `uniform_list`.

use std::ops::Range;

use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    UniformListScrollHandle, Window,
    assets::IconName as LucideIcon,
    canvas,
    component::{
        ActiveTheme as _, Sizable as _, Theme,
        table::{DataTable, TableState},
        v_flex,
    },
    div, px, uniform_list,
};

use crate::{
    components::{
        panel_placeholder,
        report_parser::{ParsedReport, format_too_large_message},
        report_parts::{StatusNotice, render_loading, render_meta_bar, render_status_notice},
        report_table::{ReportTableDelegate, ReportViewerState},
    },
    tokens::{RADIUS_CARD, ROW_HEIGHT, SPACE_2, SPACE_3, TYPE_DENSE_SIZE, TYPE_LABEL_SIZE},
};

/// Height of a table row and of its header.
const TABLE_ROW_PX: f32 = 29.0;

/// View showing a GMAT report as a virtualized monospace table or plain lines.
pub struct ReportViewer {
    state: ReportViewerState,
    table_state: Option<Entity<TableState<ReportTableDelegate>>>,
    plain_lines: Vec<SharedString>,
    plain_scroll: UniformListScrollHandle,
    cut_notice: Option<String>,
    origin: Option<String>,
    /// The width the table's columns were last fitted to.
    fitted_width: f32,
}

impl ReportViewer {
    /// Creates a `ReportViewer` from pre-parsed or non-filled state.
    pub fn new(state: ReportViewerState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut viewer = Self {
            state: ReportViewerState::Loading { name: None },
            table_state: None,
            plain_lines: Vec::new(),
            plain_scroll: UniformListScrollHandle::new(),
            cut_notice: None,
            origin: None,
            fitted_width: 0.0,
        };
        viewer.set_state(state, window, cx);
        viewer
    }

    pub fn state(&self) -> &ReportViewerState {
        &self.state
    }

    /// Note shown above a filled report that was cut before it reached the viewer.
    pub fn cut_notice(&self) -> Option<&str> {
        self.cut_notice.as_deref()
    }

    /// Sets or clears the note that says the report was cut short.
    pub fn set_cut_notice(&mut self, notice: Option<String>, cx: &mut Context<Self>) {
        self.cut_notice = notice;
        cx.notify();
    }

    /// Where the file is from, such as "run 1", shown after its name.
    pub fn origin(&self) -> Option<&str> {
        self.origin.as_deref()
    }

    pub fn set_origin(&mut self, origin: Option<String>, cx: &mut Context<Self>) {
        self.origin = origin;
        cx.notify();
    }

    /// The counts after the file name, with the file's origin first when it is known.
    fn about(&self, counts: String) -> String {
        match &self.origin {
            Some(origin) => format!("{origin}, {counts}"),
            None => counts,
        }
    }

    /// Replaces the displayed report state and rebuilds the virtualized table if needed.
    pub fn set_state(
        &mut self,
        state: ReportViewerState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.table_state = None;
        self.fitted_width = 0.0;
        self.plain_lines.clear();

        if let ReportViewerState::Filled { report, .. } = &state {
            self.load_filled_report(report, window, cx);
        }

        self.state = state;
        cx.notify();
    }

    fn load_filled_report(
        &mut self,
        report: &ParsedReport,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match report {
            ParsedReport::Table(table) => {
                let delegate = ReportTableDelegate::from_table(table);
                let entity = cx.new(|cx| {
                    TableState::new(delegate, window, cx)
                        .col_movable(false)
                        .col_resizable(true)
                        .sortable(false)
                        .row_selectable(true)
                });
                self.table_state = Some(entity);
            }
            ParsedReport::PlainLines(lines) => {
                self.plain_lines = lines.iter().cloned().map(SharedString::from).collect();
            }
            ParsedReport::Empty | ParsedReport::TooLarge { .. } => {}
        }
    }

    /// Parses raw report text and updates the viewer state.
    pub fn set_raw_report(
        &mut self,
        name: Option<String>,
        content: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = ReportViewerState::from_raw_text(name, content);
        self.set_state(state, window, cx);
    }

    /// Fits the table's columns to the width it has on screen.
    fn fit_table(&mut self, width: f32, cx: &mut Context<Self>) {
        self.fitted_width = width;
        if let Some(table) = &self.table_state {
            table.update(cx, |table, cx| refit(table, width, cx));
        }
    }

    /// An unseen layer that reads the table's width and asks for a new fit when it changed.
    fn width_probe(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let viewer = cx.entity();
        let fitted = self.fitted_width;
        canvas(
            move |bounds, window, cx| {
                let width = f32::from(bounds.size.width);
                if (width - fitted).abs() >= 1.0 {
                    fit_after_draw(&viewer, width, window, cx);
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full()
    }

    fn render_table(
        &self,
        title: &str,
        detail: &str,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let body = self.table_state.as_ref().map(|state| {
            DataTable::new(state)
                .with_size(px(TABLE_ROW_PX))
                .header_row_height(px(TABLE_ROW_PX))
                .stripe(false)
                .bordered(false)
                .accessibility_label("Report data table")
        });
        let card = div()
            .size_full()
            .overflow_hidden()
            .rounded(px(RADIUS_CARD))
            .border_1()
            .border_color(theme.border)
            .relative()
            .children(body)
            .child(self.width_probe(cx));
        v_flex()
            .id("report-viewer-table")
            .test_support()
            .aria_label(title.to_owned())
            .size_full()
            .min_h_0()
            .min_w_0()
            .bg(theme.background)
            .child(render_meta_bar(title, detail, theme))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .p(px(SPACE_3))
                    .child(card),
            )
    }

    fn render_plain_lines(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let line_count = self.plain_lines.len();
        let list = uniform_list(
            "report-plain-lines",
            line_count,
            cx.processor(|this, range: Range<usize>, _, cx| {
                let theme = cx.theme();
                range
                    .filter_map(|ix| {
                        let text = this.plain_lines.get(ix)?.clone();
                        Some(
                            div()
                                .id(("report-plain-line", ix))
                                .w_full()
                                .h(px(ROW_HEIGHT))
                                .px(px(SPACE_3))
                                .flex()
                                .items_center()
                                .whitespace_nowrap()
                                .font_family(theme.mono_font_family.clone())
                                .text_size(px(TYPE_DENSE_SIZE))
                                .text_color(theme.foreground)
                                .child(text),
                        )
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.plain_scroll)
        .size_full();

        div()
            .id("report-viewer-plain")
            .test_support()
            .aria_label("Report plain text")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_x_scroll()
            .bg(theme.background)
            .child(list)
    }

    fn render_filled(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let ReportViewerState::Filled { name, report } = &self.state else {
            return div().into_any_element();
        };
        let title = name.as_deref().unwrap_or("Report").to_owned();
        match report {
            ParsedReport::Empty => div()
                .id("report-viewer-empty")
                .test_support()
                .aria_label("Report is empty")
                .size_full()
                .bg(theme.background)
                .child(panel_placeholder(
                    LucideIcon::FileText,
                    "Report is empty",
                    "This report file contains no lines.",
                    cx,
                ))
                .into_any_element(),
            ParsedReport::TooLarge {
                byte_len,
                row_count,
                reason,
            } => render_status_notice(
                StatusNotice {
                    id: "report-viewer-too-large",
                    icon: LucideIcon::TriangleAlert,
                    title: "Report is too large to show",
                    detail: format_too_large_message(*byte_len, *row_count, *reason),
                    icon_color: theme.warning,
                },
                theme,
            )
            .into_any_element(),
            ParsedReport::Table(table) => {
                let detail = self.about(format!(
                    "{} rows, {} columns",
                    table.rows.len(),
                    table.headers.len()
                ));
                self.render_table(&title, &detail, theme, cx)
                    .into_any_element()
            }
            ParsedReport::PlainLines(lines) => {
                let detail = self.about(format!("{} lines (plain text)", lines.len()));
                v_flex()
                    .size_full()
                    .min_h_0()
                    .min_w_0()
                    .bg(theme.background)
                    .child(render_meta_bar(&title, &detail, theme))
                    .child(self.render_plain_lines(theme, cx))
                    .into_any_element()
            }
        }
    }
}

fn refit(
    table: &mut TableState<ReportTableDelegate>,
    width: f32,
    cx: &mut Context<TableState<ReportTableDelegate>>,
) {
    if table.delegate_mut().fill(width) {
        table.refresh(cx);
    }
}

/// The table cannot change while it is drawn, so the new fit waits for the frame to end.
fn fit_after_draw(viewer: &Entity<ReportViewer>, width: f32, window: &Window, cx: &mut App) {
    let viewer = viewer.clone();
    window.defer(cx, move |_, cx| {
        viewer.update(cx, |viewer, cx| viewer.fit_table(width, cx));
    });
}

impl Render for ReportViewer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        match &self.state {
            ReportViewerState::Loading { name } => {
                render_loading(name.as_deref(), &theme).into_any_element()
            }
            ReportViewerState::Missing { name, detail } => {
                let message = detail
                    .clone()
                    .or_else(|| name.as_ref().map(|n| format!("Could not find {n}.")))
                    .unwrap_or_else(|| "The requested report file is not available.".to_owned());
                render_status_notice(
                    StatusNotice {
                        id: "report-viewer-missing",
                        icon: LucideIcon::FileX,
                        title: "Report file missing",
                        detail: message,
                        icon_color: theme.danger,
                    },
                    &theme,
                )
                .into_any_element()
            }
            ReportViewerState::TooLarge {
                name,
                byte_len,
                row_count,
                reason,
            } => {
                let title = match name.as_deref() {
                    Some(name) => format!("{name} is too large to show"),
                    None => "Report is too large to show".to_owned(),
                };
                render_status_notice(
                    StatusNotice {
                        id: "report-viewer-too-large",
                        icon: LucideIcon::TriangleAlert,
                        title: &title,
                        detail: format_too_large_message(*byte_len, *row_count, *reason),
                        icon_color: theme.warning,
                    },
                    &theme,
                )
                .into_any_element()
            }
            ReportViewerState::Filled { .. } => {
                let filled = self.render_filled(&theme, cx).into_any_element();
                match &self.cut_notice {
                    Some(notice) => v_flex()
                        .size_full()
                        .min_h_0()
                        .min_w_0()
                        .child(render_cut_notice(notice, &theme))
                        .child(div().flex_1().min_h_0().min_w_0().child(filled))
                        .into_any_element(),
                    None => filled,
                }
            }
        }
    }
}

fn render_cut_notice(notice: &str, theme: &Theme) -> impl IntoElement {
    v_flex()
        .id("report-viewer-cut")
        .test_support()
        .aria_label(notice.to_owned())
        .w_full()
        .flex_shrink_0()
        .px(px(SPACE_3))
        .py(px(SPACE_2))
        .bg(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.warning)
                .child(notice.to_owned()),
        )
}
