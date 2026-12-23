//! Left side panel holding the Resources, Mission, and Output sections.

use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, resizable_panel, v_flex, v_resizable,
    },
    div,
};
use ui::components::panel_header;

use super::help_button::help_button;
use crate::mission_book::render_mission_section;
use crate::panels::workspace_files_panel::render_files_section;
use crate::resource_book::render_resources_section;
use crate::shell::MainWindow;

fn render_output_section(view: &MainWindow, cx: &Context<MainWindow>) -> impl IntoElement {
    let output_tree = view.output_tree().clone();
    let help = help_button("output-help", "Output", cx);
    v_flex()
        .id("output-section")
        .test_support()
        .size_full()
        .min_h_0()
        .child(panel_header("Output", Some(help), cx))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(output_tree),
        )
}

/// Renders the left sidebar with stacked Resources, Mission, and Output sections.
pub fn render_left_panel(
    view: &MainWindow,
    compact: bool,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let files = render_files_section(view, cx);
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

    let help = help_button("resources-help", "ResourceTree", cx);
    let resources_trailing = h_flex()
        .items_center()
        .gap_1()
        .child(help)
        .children(close_button)
        .into_any_element();
    let resources = render_resources_section(view, Some(resources_trailing), cx);
    let mission = render_mission_section(view, cx);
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
                .child(resizable_panel().child(files))
                .child(resizable_panel().child(output)),
        )
}
