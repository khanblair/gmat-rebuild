//! Bottom messages panel hosting the virtualized `MessageList`.

use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, Styled, TestSupportExt as _, Window,
    assets::IconName as LucideIcon,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div,
};
use ui::components::panel_header;

use super::help_button::help_button;
use crate::progress::{ProgressView, render_progress};
use crate::shell::MainWindow;

/// Renders the messages panel below the work area.
pub fn render_messages_panel(
    view: &MainWindow,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let theme = cx.theme();
    let focus_handle = view.messages_focus().clone();
    let message_list = view.message_list().clone();
    // Solver progress is shown only while the run has some; it stays with the run.
    let progress = view
        .runner
        .as_ref()
        .and_then(|runner| runner.solver_progress.as_ref())
        .map(|progress| render_progress(&ProgressView::from_progress(progress), theme));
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
    let header_actions = h_flex()
        .items_center()
        .gap_1()
        .child(help_button("messages-help", "index", cx))
        .child(close_button);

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
        .child(panel_header(
            "Messages",
            Some(header_actions.into_any_element()),
            cx,
        ))
        .children(progress)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .child(message_list),
        )
}
