//! Left side panel holding the Resources, Mission, and Output sections.

use gpui_kit::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, Styled,
    TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        resizable_panel, v_flex, v_resizable,
    },
    div,
};
use ui::components::{panel_header, panel_placeholder};

use crate::shell::MainWindow;

struct SectionSpec {
    header: &'static str,
    title: &'static str,
    description: &'static str,
    icon: LucideIcon,
}

const RESOURCES_SECTION: SectionSpec = SectionSpec {
    header: "Resources",
    title: "Resources tree",
    description: "Spacecraft, force models, propagators, and plots will appear here.",
    icon: LucideIcon::Layers,
};

const MISSION_SECTION: SectionSpec = SectionSpec {
    header: "Mission",
    title: "Mission sequence",
    description: "Mission commands will appear here in execution order.",
    icon: LucideIcon::ListTree,
};

fn render_output_section(view: &MainWindow, cx: &App) -> impl IntoElement {
    let output_tree = view.output_tree().clone();
    v_flex()
        .id("output-section")
        .test_support()
        .size_full()
        .min_h_0()
        .child(panel_header("Output", None, cx))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(output_tree),
        )
}

fn render_section(spec: SectionSpec, trailing: Option<AnyElement>, cx: &App) -> impl IntoElement {
    v_flex()
        .size_full()
        .min_h_0()
        .child(panel_header(spec.header, trailing, cx))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(panel_placeholder(
                    spec.icon,
                    spec.title,
                    spec.description,
                    cx,
                )),
        )
}

/// Renders the left sidebar with stacked Resources, Mission, and Output sections.
pub fn render_left_panel(
    view: &MainWindow,
    compact: bool,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let theme = cx.theme();
    let focus_handle = view.left_focus().clone();
    let close_button = compact.then(|| {
        Button::new("left-close")
            .xsmall()
            .ghost()
            .icon(LucideIcon::Close)
            .tooltip("Close side panel (Esc)")
            .accessibility_label("Close side panel")
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
            }))
            .into_any_element()
    });

    let resources = render_section(RESOURCES_SECTION, close_button, cx);
    let mission = render_section(MISSION_SECTION, None, cx);
    let output = render_output_section(view, cx);

    v_flex()
        .id("left-panel")
        .test_support()
        .size_full()
        .min_w_0()
        .bg(theme.sidebar)
        .border_r_1()
        .border_color(theme.sidebar_border)
        .track_focus(&focus_handle)
        .tab_stop(true)
        .focus_visible(|style| style.border_2().border_color(theme.ring))
        .child(
            v_resizable("left-panel-sections")
                .child(resizable_panel().child(resources))
                .child(resizable_panel().child(mission))
                .child(resizable_panel().child(output)),
        )
}
