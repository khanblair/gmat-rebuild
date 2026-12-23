//! Bottom status bar rendered with GPUI Kit's `StatusBar`.

use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, Window,
    component::{ActiveTheme as _, Theme, status_bar::StatusBar},
    div, px,
};
use ui::{
    components::{PermissionMode, escape_visible_text},
    tokens::{STATUS_BAR_HEIGHT, TYPE_LABEL_SIZE, WindowTier},
};

use crate::shell::MainWindow;

/// The permission mode as text. Its menu lives in the agent panel, so it cannot open from here.
fn render_mode_label(view: &MainWindow, theme: &Theme) -> impl IntoElement + use<> {
    let mode = match view.desired_agent_mode.lock() {
        Ok(guard) => *guard,
        Err(_) => PermissionMode::default(),
    };
    let mode_text = format!("Mode: {}", mode.label());
    // While bypass is on, the bar says so in the danger colour, so it stays visible.
    let mode_color = if mode == PermissionMode::Bypass {
        theme.danger
    } else {
        theme.muted_foreground
    };
    div()
        .id("sb-permission-mode")
        .test_support()
        .aria_label(format!("Permission mode: {}", mode.label()))
        .text_size(px(TYPE_LABEL_SIZE))
        .text_color(mode_color)
        .child(mode_text)
}

/// Renders the 24 px status bar with sync state, permission mode, model,
/// engine version, and active layout tier.
pub fn render_status_bar(
    view: &MainWindow,
    tier: WindowTier,
    _: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let theme = cx.theme();
    let notice = view
        .notice()
        .map(|text| escape_visible_text(text).text)
        .or_else(|| {
            view.runner_message()
                .map(|text| escape_visible_text(text).text)
        })
        .unwrap_or_else(|| "No mission".to_owned());
    let engine_text = match view.engine_version() {
        Some(version) => format!("Engine: {}", escape_visible_text(version).text),
        None => "Engine: GMAT R2026a".to_owned(),
    };

    let mode_label = render_mode_label(view, theme);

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
        .left(mode_label)
        .right(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child("Model: None"),
        )
        .right(
            div()
                .id("sb-engine-version")
                .test_support()
                .aria_label(engine_text.clone())
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(engine_text),
        )
        .right(
            div()
                .text_size(px(TYPE_LABEL_SIZE))
                .text_color(theme.muted_foreground)
                .child(tier.label()),
        )
}
