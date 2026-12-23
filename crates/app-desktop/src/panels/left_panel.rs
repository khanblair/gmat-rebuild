//! Left side panel: the outline of four sections, and under it a resizable pane with the command
//! panel and the command summary. The pane shows only while a command is selected or the summary
//! is open.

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

use crate::panels::outline::render_outline;
use crate::shell::MainWindow;
use crate::summary_book::render_summary_panel;

/// The command panel and the summary, stacked, or nothing when neither is shown.
fn render_detail(view: &MainWindow, cx: &App) -> Option<AnyElement> {
    let book = &view.mission_book;
    let command_selected = book.tree.read(cx).selected().is_some();
    if !command_selected && !book.summary.open {
        return None;
    }
    let mut split = v_resizable("left-detail-split");
    if command_selected {
        split = split.child(
            resizable_panel().child(
                div()
                    .size_full()
                    .min_h_0()
                    .overflow_hidden()
                    .child(book.panel.clone()),
            ),
        );
    }
    if book.summary.open {
        split = split.child(resizable_panel().child(render_summary_panel(&book.summary)));
    }
    Some(split.into_any_element())
}

/// Renders the left sidebar: the outline, and the detail pane under it when one is shown.
pub fn render_left_panel(
    view: &MainWindow,
    compact: bool,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let theme = cx.theme();
    let sidebar = theme.sidebar;
    let sidebar_border = theme.sidebar_border;
    let ring = theme.ring;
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
    let outline = render_outline(view, close_button, cx);
    let body: AnyElement = match render_detail(view, cx) {
        Some(detail) => v_resizable("left-panel-sections")
            .child(resizable_panel().child(outline))
            .child(resizable_panel().child(detail))
            .into_any_element(),
        None => outline.into_any_element(),
    };

    v_flex()
        .id("left-panel")
        .test_support()
        .size_full()
        .min_w_0()
        .bg(sidebar)
        .border_r_1()
        .border_color(sidebar_border)
        .track_focus(&focus_handle)
        .tab_stop(true)
        .focus_visible(move |style| style.border_2().border_color(ring))
        .child(body)
}
