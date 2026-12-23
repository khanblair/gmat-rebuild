//! Modal overlay frame hosting `ui::components::ProviderSettings`.

use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement as _,
    Styled, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, px,
};
use ui::tokens::{SPACE_2, SPACE_5};

use crate::shell::MainWindow;
use crate::ui_settings::ScriptNameDisplay;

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
                .child(
                    v_flex()
                        .size_full()
                        .min_h_0()
                        .gap(px(SPACE_2))
                        .child(render_display_row(view, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .child(view.provider_settings().clone()),
                        ),
                ),
        )
}

/// The display choices: when a field shows its GMAT script name. The chosen one is filled.
fn render_display_row(view: &MainWindow, cx: &mut Context<MainWindow>) -> impl IntoElement + use<> {
    let current = view.resource_book.script_names;
    let choice = |value: ScriptNameDisplay, cx: &mut Context<MainWindow>| {
        let id = match value {
            ScriptNameDisplay::Always => "settings-script-names-always",
            ScriptNameDisplay::OnHover => "settings-script-names-on-hover",
        };
        let button = Button::new(id)
            .small()
            .label(format!("Field script names: {}", value.label()))
            .accessibility_label(format!("Show field script names: {}", value.label()))
            .tab_stop(true)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.set_script_name_display(value, window, cx);
            }));
        if value == current {
            button.primary()
        } else {
            button.outline()
        }
    };
    h_flex()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .gap(px(SPACE_2))
        .child(choice(ScriptNameDisplay::Always, cx))
        .child(choice(ScriptNameDisplay::OnHover, cx))
}
