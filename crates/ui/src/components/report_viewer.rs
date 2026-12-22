//! Virtualized report viewer backed by `gpui-kit`'s `DataTable` and `uniform_list`.

use std::ops::Range;

use gpui_kit::{
    AppContext as _, Context, Entity, Hsla, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement as _, Styled, TestSupportExt as _,
    UniformListScrollHandle, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Icon, Sizable as _, Theme, h_flex,
        skeleton::Skeleton,
        spinner::Spinner,
        table::{DataTable, TableState},
        v_flex,
    },
    div, px, uniform_list,
};

use crate::{
    components::{
        panel_placeholder,
        report_parser::{ParsedReport, format_too_large_message},
        report_table::{ReportTableDelegate, ReportViewerState},
    },
    tokens::{
        CONTROL_HEIGHT, ICON_SMALL, ROW_HEIGHT, SPACE_2, SPACE_3, SPACE_4, TYPE_DENSE_SIZE,
        TYPE_LABEL_SIZE,
    },
};

struct StatusNotice<'a> {
    id: &'static str,
    icon: LucideIcon,
    title: &'a str,
    detail: String,
    icon_color: Hsla,
}

/// View showing a GMAT report as a virtualized monospace table or plain lines.
pub struct ReportViewer {
    state: ReportViewerState,
    table_state: Option<Entity<TableState<ReportTableDelegate>>>,
    plain_lines: Vec<SharedString>,
    plain_scroll: UniformListScrollHandle,
    cut_notice: Option<String>,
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

    /// Replaces the displayed report state and rebuilds the virtualized table if needed.
    pub fn set_state(
        &mut self,
        state: ReportViewerState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.table_state = None;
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

    fn render_table(&self, title: &str, detail: &str, theme: &Theme) -> impl IntoElement {
        let body = self.table_state.as_ref().map(|state| {
            DataTable::new(state)
                .with_size(px(ROW_HEIGHT))
                .header_row_height(px(ROW_HEIGHT))
                .stripe(true)
                .bordered(true)
                .accessibility_label("Report data table")
        });
        v_flex()
            .id("report-viewer-table")
            .test_support()
            .aria_label(title.to_owned())
            .size_full()
            .min_h_0()
            .min_w_0()
            .bg(theme.background)
            .child(render_meta_bar(title, detail, theme))
            .child(div().flex_1().min_h_0().min_w_0().children(body))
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
                let detail = format!("{} rows, {} columns", table.rows.len(), table.headers.len());
                self.render_table(&title, &detail, theme).into_any_element()
            }
            ParsedReport::PlainLines(lines) => {
                let detail = format!("{} lines (plain text)", lines.len());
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

fn render_loading(name: Option<&str>, theme: &Theme) -> impl IntoElement {
    let label = match name {
        Some(name) => format!("Loading {name}"),
        None => "Loading report".to_owned(),
    };
    v_flex()
        .id("report-viewer-loading")
        .test_support()
        .aria_label(label.clone())
        .size_full()
        .p(px(SPACE_4))
        .gap(px(SPACE_3))
        .bg(theme.background)
        .child(
            h_flex()
                .items_center()
                .gap(px(SPACE_2))
                .child(Spinner::new().xsmall().color(theme.muted_foreground))
                .child(
                    div()
                        .text_size(px(TYPE_DENSE_SIZE))
                        .text_color(theme.muted_foreground)
                        .child(label),
                ),
        )
        .child(Skeleton::new().h(px(ROW_HEIGHT)))
        .child(Skeleton::new().secondary().h(px(ROW_HEIGHT)))
        .child(Skeleton::new().h(px(ROW_HEIGHT)))
}

fn render_meta_bar(title: &str, detail: &str, theme: &Theme) -> impl IntoElement {
    h_flex()
        .w_full()
        .h(px(CONTROL_HEIGHT))
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .gap(px(SPACE_3))
        .px(px(SPACE_3))
        .bg(theme.muted)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.foreground)
                .child(title.to_owned()),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(detail.to_owned()),
        )
}

fn render_status_notice(notice: StatusNotice<'_>, theme: &Theme) -> impl IntoElement {
    v_flex()
        .id(notice.id)
        .test_support()
        .aria_label(notice.title.to_owned())
        .size_full()
        .p(px(SPACE_4))
        .gap(px(SPACE_2))
        .bg(theme.background)
        .child(
            h_flex()
                .items_center()
                .gap(px(SPACE_2))
                .child(
                    Icon::new(notice.icon)
                        .with_size(px(ICON_SMALL))
                        .text_color(notice.icon_color),
                )
                .child(
                    div()
                        .text_size(px(TYPE_DENSE_SIZE))
                        .text_color(theme.foreground)
                        .child(notice.title.to_owned()),
                ),
        )
        .child(
            div()
                .text_size(px(TYPE_DENSE_SIZE))
                .text_color(theme.muted_foreground)
                .child(notice.detail),
        )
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
