//! Bottom status bar rendered with GPUI Kit's `StatusBar`.

use gpui_kit::{
    Context, IntoElement, ParentElement, Styled, Window,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        status_bar::StatusBar,
    },
    div, px,
};
use ui::tokens::{STATUS_BAR_HEIGHT, TYPE_LABEL_SIZE, WindowTier};

use crate::shell::MainWindow;

/// Renders the 24 px status bar with sync state, permission mode, model,
/// engine version, and active layout tier.
pub fn render_status_bar(
    view: &MainWindow,
    tier: WindowTier,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let theme = cx.theme();
    let notice = view.notice().unwrap_or("No mission");

    let mode_button = Button::new("sb-permission-mode")
        .xsmall()
        .ghost()
        .label("Mode: Ask")
        .tooltip("Permission mode menu is not available yet")
        .accessibility_label("Permission mode: Ask")
        .on_click(cx.listener(|this, _, _, cx| {
            this.set_notice("Permission mode menu is not available yet.", cx);
        }));

    StatusBar::new()
        .h(px(STATUS_BAR_HEIGHT))
        .flex_shrink_0()
        .bg(theme.status_bar)
        .border_t_1()
        .border_color(theme.status_bar_border)
        .text_size(px(TYPE_LABEL_SIZE))
        .left(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(notice),
        )
        .left(mode_button)
        .right(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child("Model: None"),
        )
        .right(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child("Engine: GMAT R2026a"),
        )
        .right(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(tier.label()),
        )
}
