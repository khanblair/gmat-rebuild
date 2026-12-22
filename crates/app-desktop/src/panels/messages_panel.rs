//! Bottom messages panel placeholder.

use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        v_flex,
    },
    div,
};
use ui::components::{panel_header, panel_placeholder};

use crate::shell::MainWindow;

/// Renders the messages panel below the work area.
pub fn render_messages_panel(
    view: &MainWindow,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let theme = cx.theme();
    let focus_handle = view.messages_focus().clone();
    let close_button = Button::new("messages-close")
        .xsmall()
        .ghost()
        .icon(LucideIcon::Close)
        .tooltip("Hide messages panel (Cmd+J)")
        .accessibility_label("Hide messages panel")
        .on_click(cx.listener(|this, _, window, cx| {
            this.toggle_messages_panel(window, cx);
        }))
        .into_any_element();

    v_flex()
        .id("messages-panel")
        .test_support()
        .size_full()
        .min_h_0()
        .min_w_0()
        .bg(theme.background)
        .border_t_1()
        .border_color(theme.border)
        .track_focus(&focus_handle)
        .tab_stop(true)
        .focus_visible(|style| style.border_2().border_color(theme.ring))
        .child(panel_header("Messages", Some(close_button), cx))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(panel_placeholder(
                    LucideIcon::SquareTerminal,
                    "No messages yet",
                    "Engine messages, warnings, errors, and solver status will appear here after a load or run.",
                    cx,
                )),
        )
}
