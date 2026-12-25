//! Left side panel: the outline of four sections, under it the command panel, and the theme
//! switch at the bottom. The command panel shows while a command is selected and it is not closed.
//! It starts at its share of the height, and the divider above it can be dragged. The command
//! summary is a document tab.

use gpui_kit::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, Styled,
    TestSupportExt as _, Window,
    component::{ActiveTheme as _, resizable_panel, v_flex, v_resizable},
    div, px,
};
use ui::tokens::{PANEL_GAP, STATUS_BAR_HEIGHT, TOOLBAR_HEIGHT};

use crate::panels::outline::render_outline;
use crate::panels::outline_footer::theme_switch;
use crate::shell::MainWindow;

/// The command panel's share of the outline's height before the divider is dragged.
const DETAIL_SHARE: f32 = 0.4;

/// The height of the theme switch under the outline and the command panel.
const FOOTER_HEIGHT: f32 = 48.0;

/// The command panel, or nothing when no command is selected or it was closed. The summary is a
/// document tab.
fn render_detail(view: &MainWindow, cx: &App) -> Option<AnyElement> {
    let book = &view.mission_book;
    let command_selected = book.tree.read(cx).selected().is_some();
    if !command_selected || book.panel_closed {
        return None;
    }
    Some(
        div()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .child(book.panel.clone())
            .into_any_element(),
    )
}

/// Renders the left sidebar: the outline, and the detail pane under it when one is shown.
pub fn render_left_panel(
    view: &MainWindow,
    window: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let ring = cx.theme().ring;
    let focus_handle = view.left_focus().clone();
    let body = div()
        .flex_1()
        .min_h_0()
        .child(render_split(view, window, cx));

    v_flex()
        .id("left-panel")
        .test_support()
        .size_full()
        .min_w_0()
        .track_focus(&focus_handle)
        .tab_stop(true)
        .focus_visible(move |style| style.border_2().border_color(ring))
        .child(body)
        .child(theme_switch(view, cx))
}

/// The outline over the command panel, with a divider between them while the panel shows.
fn render_split(view: &MainWindow, window: &Window, cx: &mut Context<MainWindow>) -> AnyElement {
    let outline = div()
        .size_full()
        .min_h_0()
        .child(render_outline(view, cx))
        .into_any_element();
    let Some(detail) = render_detail(view, cx) else {
        return outline;
    };
    let outline_height = f32::from(window.viewport_size().height)
        - TOOLBAR_HEIGHT
        - STATUS_BAR_HEIGHT
        - PANEL_GAP
        - FOOTER_HEIGHT;
    let detail = div()
        .size_full()
        .min_h_0()
        .border_t_1()
        .border_color(cx.theme().border)
        .child(detail);
    v_resizable("left-panel-sections")
        .child(resizable_panel().child(outline))
        .child(
            resizable_panel()
                .size(px((outline_height * DETAIL_SHARE).max(0.0)))
                .child(detail),
        )
        .into_any_element()
}
