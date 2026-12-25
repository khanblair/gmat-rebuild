//! Center work area: one row of document tabs over the focused tab's content. From 1600 px wide
//! the row splits into two groups side by side: scripts and resource forms on the left, plots and
//! reports on the right. Each group has its own row.

use gpui_kit::{
    AnyElement, App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled,
    TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{ActiveTheme as _, h_resizable, resizable_panel, v_flex},
    div, px,
};
use ui::components::{PlaceholderAction, panel_placeholder, panel_placeholder_with_actions};
use ui::tokens::RADIUS_CARD;

use crate::documents::{DocKind, Documents, Group};
use crate::panels::doc_tabs::render_tab_row;
use crate::panels::summary_tab::render_summary_tab;
use crate::shell::MainWindow;
use crate::shell_documents::PLOT_KEY;

/// The views the work area's tabs show. Each tab takes the one it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkTab {
    Script,
    Resource,
    Plot,
    Report,
}

impl WorkTab {
    fn icon(self) -> LucideIcon {
        match self {
            Self::Script | Self::Report => LucideIcon::FileText,
            Self::Resource => LucideIcon::Layers,
            Self::Plot => LucideIcon::Globe,
        }
    }

    fn placeholder(self) -> (&'static str, &'static str) {
        match self {
            Self::Script => (
                "Script editor",
                "GMAT mission script text and inline diagnostics will open here.",
            ),
            Self::Resource => (
                "Resource panel",
                "Properties and units for the selected resource will open here.",
            ),
            Self::Plot => (
                "Plots and 3D view",
                "Orbit views, ground tracks, and XY plots with data tables will open here.",
            ),
            Self::Report => (
                "Report viewer",
                "Generated report files and run summaries will open here as tables.",
            ),
        }
    }
}

/// Renders the center work area: the tab row or rows, and the focused tab's content.
pub fn render_work_area(
    view: &MainWindow,
    window: &Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let width = f32::from(window.viewport_size().width);
    let focus_handle = view.work_focus().clone();
    let body = if Documents::is_wide(width) {
        render_wide_split(view, width, cx).into_any_element()
    } else {
        render_one_group(view, width, cx).into_any_element()
    };

    v_flex()
        .id("work-area")
        .test_support()
        .size_full()
        .min_w_0()
        .min_h_0()
        .bg(theme.background)
        .rounded(px(RADIUS_CARD - 1.0))
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .track_focus(&focus_handle)
        .tab_stop(true)
        .focus_visible(|style| style.border_color(theme.ring))
        .child(body)
}

/// Below 1600 px: one row of every tab, and the focused tab's content under it.
fn render_one_group(view: &MainWindow, width: f32, cx: &Context<MainWindow>) -> impl IntoElement {
    group_column(
        render_tab_row(view, "doc-tabs", Group::Left, width, cx),
        render_doc_body(
            view,
            view.documents.group_selected(Group::Left, width),
            None,
            cx,
        ),
    )
}

/// From 1600 px: two groups side by side, each with its own row and its own shown tab.
fn render_wide_split(view: &MainWindow, width: f32, cx: &Context<MainWindow>) -> impl IntoElement {
    let left = view.documents.group_selected(Group::Left, width);
    let right = view.documents.group_selected(Group::Right, width);
    div().flex_1().min_h_0().min_w_0().child(
        h_resizable("work-area-wide-split")
            .child(resizable_panel().child(group_column(
                render_tab_row(view, "doc-tabs-left", Group::Left, width, cx),
                render_doc_body(view, left, None, cx),
            )))
            .child(resizable_panel().child(group_column(
                render_tab_row(view, "doc-tabs-right", Group::Right, width, cx),
                render_doc_body(view, right, Some(DocKind::Plot), cx),
            ))),
    )
}

/// One group: its tab row, then its content filling the rest.
fn group_column(row: impl IntoElement, body: impl IntoElement) -> impl IntoElement {
    v_flex()
        .size_full()
        .min_w_0()
        .min_h_0()
        .child(row)
        .child(body)
}

/// A plot, or every plot side by side. Each says itself when there is nothing to plot.
fn plot_body(view: &MainWindow, key: &str, cx: &Context<MainWindow>) -> AnyElement {
    div()
        .id("doc-body-plot")
        .test_support()
        .size_full()
        .min_h_0()
        .min_w_0()
        .track_focus(&view.part_focus.plot)
        .child(view.plot_pane(key, cx))
        .into_any_element()
}

/// The content of the tab at `shown`: a script editor, the resource form, the plot view or the
/// report viewer. With no tab, a group shows the view named by `empty`, or says nothing is open.
fn render_doc_body(
    view: &MainWindow,
    shown: Option<usize>,
    empty: Option<DocKind>,
    cx: &Context<MainWindow>,
) -> AnyElement {
    let doc = shown.map(|index| &view.documents.tabs()[index]);
    let content = match doc.map(|doc| (doc.kind, doc.key.as_str())) {
        Some((DocKind::Script, key)) => view
            .script_pane_for_key(key)
            .map(|pane| pane.into_any_element()),
        Some((DocKind::Resource, _)) => Some(view.resource_book.panel.clone().into_any_element()),
        Some((DocKind::Plot, key)) => Some(plot_body(view, key, cx)),
        Some((DocKind::Report, _)) => view
            .report_viewer()
            .map(|viewer| viewer.clone().into_any_element()),
        Some((DocKind::Command, _)) => Some(render_summary_tab(view, cx)),
        Some((DocKind::Record, _)) => view
            .record
            .view
            .as_ref()
            .map(|record| record.clone().into_any_element()),
        None if empty == Some(DocKind::Plot) => Some(plot_body(view, PLOT_KEY, cx)),
        None => None,
    };
    let content = content.unwrap_or_else(|| empty_body(doc.map(|doc| doc.kind), cx));
    div()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .child(content)
        .into_any_element()
}

/// The placeholder for a tab with nothing to show. The report placeholder offers a run. The
/// resource placeholder has no step the app can do here.
fn empty_body(kind: Option<DocKind>, cx: &Context<MainWindow>) -> AnyElement {
    match kind {
        Some(DocKind::Report) => {
            let (title, description) = WorkTab::Report.placeholder();
            let weak = cx.entity().downgrade();
            let run = PlaceholderAction::new("work-area-run", "Run mission", move |window, cx| {
                let _ = weak.update(cx, |this, cx| this.request_run(window, cx));
            });
            let icon = WorkTab::Report.icon();
            panel_placeholder_with_actions(icon, title, description, vec![run], cx)
                .into_any_element()
        }
        Some(DocKind::Resource) => {
            let (title, description) = WorkTab::Resource.placeholder();
            panel_placeholder(WorkTab::Resource.icon(), title, description, cx).into_any_element()
        }
        _ => no_open_tabs(cx),
    }
}

/// What a group with no tab says.
fn no_open_tabs(cx: &App) -> AnyElement {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .p(px(20.0))
        .child(
            v_flex()
                .max_w(px(360.0))
                .items_center()
                .gap(px(6.0))
                .text_center()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("No open tabs"),
                )
                .child(
                    div().text_color(cx.theme().muted_foreground).child(
                        "Pick a resource, a command or a run in the outline to open it here.",
                    ),
                ),
        )
        .into_any_element()
}
