//! Center work area with tabs, plus side-by-side script and plot in wide windows.

use gpui_kit::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement, Styled,
    TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, h_resizable, resizable_panel,
        tab::{Tab, TabBar},
        v_flex,
    },
    div, px,
};
use ui::{
    components::{ReportViewer, ResourcePanel, panel_header, panel_placeholder},
    tokens::CONTROL_HEIGHT,
};

use super::help_button::help_button;
use crate::{plots::PlotWorkspace, script_pane::ScriptPane, shell::MainWindow};

/// The views the work area tabs show. Each tab takes the one it needs.
struct WorkBodies {
    report: Option<Entity<ReportViewer>>,
    /// The Script tab: the row of open files above the shown file's editor.
    script: AnyElement,
    plots: Entity<PlotWorkspace>,
    resource: Entity<ResourcePanel>,
}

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

    /// The GMAT help page for this tab. The resource tab has none of its own, so it gets the index.
    fn help_page(self) -> &'static str {
        match self {
            Self::Script => "ScriptEditor",
            Self::Resource => "index",
            Self::Plot => "XYPlot",
            Self::Report => "Output",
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

    let bodies = WorkBodies {
        report: view.report_viewer().cloned(),
        script: render_script_tab_body(view, cx),
        plots: view.plot_workspace().clone(),
        resource: view.resource_book.panel.clone(),
    };
    let body = if wide {
        render_wide_split(active_tab, bodies, cx).into_any_element()
    } else {
        render_tab_body(active_tab, bodies, cx).into_any_element()
    };
    // The narrow window has one header-less body, so its Help button sits beside the tabs.
    let tab_row = render_tab_row(tab_bar, active_tab, wide, cx);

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
        .child(tab_row)
        .child(body)
}

/// The tab bar. The narrow window has one header-less body, so its Help button sits beside the tabs.
fn render_tab_row(
    tab_bar: TabBar,
    active_tab: WorkTab,
    wide: bool,
    cx: &Context<MainWindow>,
) -> AnyElement {
    if wide {
        return tab_bar.into_any_element();
    }
    h_flex()
        .w_full()
        .min_w_0()
        .child(div().flex_1().min_w_0().child(tab_bar))
        .child(help_button("work-area-help", active_tab.help_page(), cx))
        .into_any_element()
}

/// The Script tab body: the row of open files above the shown file's editor.
fn render_script_tab_body(view: &MainWindow, cx: &Context<MainWindow>) -> AnyElement {
    v_flex()
        .size_full()
        .min_h_0()
        .min_w_0()
        .child(render_script_tabs(view, cx))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .child(view.script_pane.clone()),
        )
        .into_any_element()
}

/// One tab per open file, the mission's script first. A file tab has a Close control.
fn render_script_tabs(view: &MainWindow, cx: &Context<MainWindow>) -> AnyElement {
    let panes = view.script_panes();
    let shown = view.script_pane.entity_id();
    let selected = panes
        .iter()
        .position(|pane| pane.entity_id() == shown)
        .unwrap_or(0);
    let labels: Vec<String> = panes
        .iter()
        .map(|pane| script_tab_label(pane, cx))
        .collect();
    let tabs = TabBar::new("script-file-tabs")
        .underline()
        .h(px(CONTROL_HEIGHT))
        .selected_index(selected)
        .on_click(cx.listener(|this, index: &usize, _, cx| {
            this.show_script_tab(*index, cx);
        }))
        .children(
            labels
                .into_iter()
                .map(|label| Tab::new().label(label.clone()).aria_label(label)),
        );
    let close = (!view.shown_is_mission()).then(|| {
        Button::new("script-close-file")
            .small()
            .ghost()
            .label("Close file")
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_script_file(window, cx);
            }))
            .into_any_element()
    });
    h_flex()
        .w_full()
        .min_w_0()
        .child(div().flex_1().min_w_0().child(tabs))
        .children(close)
        .into_any_element()
}

/// The tab label: the file's path in the folder, with a mark while it holds unsaved text.
fn script_tab_label(pane: &Entity<ScriptPane>, cx: &Context<MainWindow>) -> String {
    let pane = pane.read(cx);
    let name = pane.open_path().unwrap_or("No mission");
    if pane.is_dirty(cx) {
        format!("{name} *")
    } else {
        name.to_owned()
    }
}

fn render_tab_body(active_tab: WorkTab, bodies: WorkBodies, cx: &App) -> impl IntoElement {
    let content = if active_tab == WorkTab::Report {
        bodies.report.map(|viewer| viewer.into_any_element())
    } else if active_tab == WorkTab::Script {
        Some(bodies.script.into_any_element())
    } else if active_tab == WorkTab::Plot {
        Some(bodies.plots.into_any_element())
    } else if active_tab == WorkTab::Resource {
        Some(bodies.resource.into_any_element())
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
    bodies: WorkBodies,
    cx: &Context<MainWindow>,
) -> impl IntoElement {
    let primary_tab = if active_tab == WorkTab::Plot {
        WorkTab::Script
    } else {
        active_tab
    };
    let (left_title, left_desc) = primary_tab.placeholder();
    let left_body = if primary_tab == WorkTab::Report {
        bodies.report.map(|viewer| viewer.into_any_element())
    } else if primary_tab == WorkTab::Script {
        Some(bodies.script.into_any_element())
    } else if primary_tab == WorkTab::Resource {
        Some(bodies.resource.into_any_element())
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
                        .child(panel_header(
                            primary_tab.label(),
                            Some(help_button("script-help", primary_tab.help_page(), cx)),
                            cx,
                        ))
                        .child(div().flex_1().min_h_0().child(left_body)),
                ),
            )
            .child(
                resizable_panel().child(
                    v_flex()
                        .size_full()
                        .min_w_0()
                        .min_h_0()
                        .child(panel_header(
                            "Plot",
                            Some(help_button("plot-help", WorkTab::Plot.help_page(), cx)),
                            cx,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .child(bodies.plots.into_any_element()),
                        ),
                ),
            ),
    )
}
