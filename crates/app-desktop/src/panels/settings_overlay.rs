//! Modal overlay frame hosting `ui::components::ProviderSettings`.

use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, Window, component::ActiveTheme as _, div, px,
};
use ui::tokens::SPACE_5;

use crate::shell::MainWindow;

const SETTINGS_DIALOG_MAX_WIDTH: f32 = 720.0;
const SETTINGS_DIALOG_MAX_HEIGHT: f32 = 580.0;
const SETTINGS_DIALOG_MIN_WIDTH: f32 = 320.0;
const SETTINGS_DIALOG_MIN_HEIGHT: f32 = 320.0;

/// Renders the provider settings modal over a scrim that blocks clicks underneath.
pub fn render_settings_overlay(
    view: &MainWindow,
    window: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement + use<> {
    let overlay_color = cx.theme().overlay;
    let viewport = window.viewport_size();
    let max_w = (f32::from(viewport.width) - SPACE_5 * 2.0).max(SETTINGS_DIALOG_MIN_WIDTH);
    let max_h = (f32::from(viewport.height) - SPACE_5 * 2.0).max(SETTINGS_DIALOG_MIN_HEIGHT);
    let width = SETTINGS_DIALOG_MAX_WIDTH.min(max_w);
    let height = SETTINGS_DIALOG_MAX_HEIGHT.min(max_h);

    div()
        .id("provider-settings-overlay")
        .test_support()
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .bg(overlay_color)
        .on_click(cx.listener(|this, _, window, cx| {
            this.close_provider_settings(window, cx);
        }))
        .child(
            div()
                .id("provider-settings-dialog-frame")
                .test_support()
                .w(px(width))
                .h(px(height))
                .min_w_0()
                .min_h_0()
                .occlude()
                .on_click(|_, _, cx| {
                    cx.stop_propagation();
                })
                .child(view.provider_settings().clone()),
        )
}
