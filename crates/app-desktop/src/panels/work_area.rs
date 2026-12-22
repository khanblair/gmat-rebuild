//! Center work area with tabs, plus side-by-side script and plot in wide windows.

use gpui_kit::{
    App, Context, Entity, InteractiveElement, IntoElement, ParentElement, Styled,
    TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, h_resizable, resizable_panel,
        tab::{Tab, TabBar},
        v_flex,
    },
    div, px,
};
use ui::{
    components::{ReportViewer, panel_header, panel_placeholder},
    tokens::CONTROL_HEIGHT,
};

use crate::{script_pane::ScriptPane, shell::MainWindow};

/// Tabs shown in the center work area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkTab {
    Script,
    Resource,
    Plot,
    Report,
}

impl WorkTab {
    pub const ALL: &'static [Self] = &[Self::Script, Self::Resource, Self::Plot, Self::Report];

    pub fn index(self) -> usize {
        match self {
            Self::Script => 0,
            Self::Resource => 1,
            Self::Plot => 2,
            Self::Report => 3,
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or(Self::Script)
    }

    pub fn next(self) -> Self {
        Self::from_index((self.index() + 1) % Self::ALL.len())
    }

    pub fn prev(self) -> Self {
        Self::from_index((self.index() + Self::ALL.len() - 1) % Self::ALL.len())
    }

    fn label(self) -> &'static str {
        match self {
            Self::Script => "Script",
            Self::Resource => "Resource",
            Self::Plot => "Plot",
            Self::Report => "Report",
        }
    }

    fn icon(self) -> LucideIcon {
        match self {
            Self::Script => LucideIcon::FileText,
            Self::Resource => LucideIcon::Layers,
            Self::Plot => LucideIcon::Globe,
            Self::Report => LucideIcon::FileText,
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

/// Renders the center work area tabs and placeholder content.
pub fn render_work_area(
    view: &MainWindow,
    wide: bool,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let active_tab = view.active_tab();
    let focus_handle = view.work_focus().clone();

    let tab_bar = TabBar::new("work-area-tabs")
        .underline()
        .h(px(CONTROL_HEIGHT))
        .bg(theme.tab_bar)
        .border_b_1()
        .border_color(theme.border)
        .selected_index(active_tab.index())
        .on_click(cx.listener(|this, index: &usize, _, cx| {
            this.set_active_tab(WorkTab::from_index(*index), cx);
        }))
        .children(
            WorkTab::ALL
                .iter()
                .map(|tab| Tab::new().label(tab.label()).aria_label(tab.label())),
        );

    let report_viewer = view.report_viewer().cloned();
    let script = view.script_pane.clone();
    let body = if wide {
        render_wide_split(active_tab, report_viewer, script, cx).into_any_element()
    } else {
        render_tab_body(active_tab, report_viewer, script, cx).into_any_element()
    };

    v_flex()
        .id("work-area")
        .test_support()
        .size_full()
        .min_w_0()
        .min_h_0()
        .bg(theme.background)
        .track_focus(&focus_handle)
        .tab_stop(true)
        .focus_visible(|style| style.border_2().border_color(theme.ring))
        .child(tab_bar)
        .child(body)
}

fn render_tab_body(
    active_tab: WorkTab,
    report_viewer: Option<Entity<ReportViewer>>,
    script: Entity<ScriptPane>,
    cx: &App,
) -> impl IntoElement {
    let content = if active_tab == WorkTab::Report {
        report_viewer.map(|viewer| viewer.into_any_element())
    } else if active_tab == WorkTab::Script {
        Some(script.into_any_element())
    } else {
        None
    }
    .unwrap_or_else(|| {
        let (title, description) = active_tab.placeholder();
        panel_placeholder(active_tab.icon(), title, description, cx).into_any_element()
    });
    div()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .child(content)
}

fn render_wide_split(
    active_tab: WorkTab,
    report_viewer: Option<Entity<ReportViewer>>,
    script: Entity<ScriptPane>,
    cx: &App,
) -> impl IntoElement {
    let primary_tab = if active_tab == WorkTab::Plot {
        WorkTab::Script
    } else {
        active_tab
    };
    let (left_title, left_desc) = primary_tab.placeholder();
    let (right_title, right_desc) = WorkTab::Plot.placeholder();
    let left_body = if primary_tab == WorkTab::Report {
        report_viewer.map(|viewer| viewer.into_any_element())
    } else if primary_tab == WorkTab::Script {
        Some(script.into_any_element())
    } else {
        None
    }
    .unwrap_or_else(|| {
        panel_placeholder(primary_tab.icon(), left_title, left_desc, cx).into_any_element()
    });

    div().flex_1().min_h_0().min_w_0().child(
        h_resizable("work-area-wide-split")
            .child(
                resizable_panel().child(
                    v_flex()
                        .size_full()
                        .min_w_0()
                        .min_h_0()
                        .child(panel_header(primary_tab.label(), None, cx))
                        .child(div().flex_1().min_h_0().child(left_body)),
                ),
            )
            .child(
                resizable_panel().child(
                    v_flex()
                        .size_full()
                        .min_w_0()
                        .min_h_0()
                        .child(panel_header("Plot", None, cx))
                        .child(div().flex_1().min_h_0().child(panel_placeholder(
                            LucideIcon::Globe,
                            right_title,
                            right_desc,
                            cx,
                        ))),
                ),
            ),
    )
}
