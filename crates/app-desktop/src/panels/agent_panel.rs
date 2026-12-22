//! Right-hand agent panel hosting `ui::components::AgentPanel`.

use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement as _, StatefulInteractiveElement as _,
    Styled, Window, component::ActiveTheme as _, div, px,
};
#[cfg(test)]
pub use ui::components::AgentEntryView;
use ui::tokens::{AGENT_PANEL_DEFAULT_WIDTH, AGENT_PANEL_MIN_WIDTH};

use crate::shell::MainWindow;

/// Renders the docked or overlay agent panel entity.
pub fn render_agent_panel(
    view: &MainWindow,
    _: &mut Window,
    _: &mut Context<MainWindow>,
) -> impl IntoElement {
    div()
        .size_full()
        .min_w_0()
        .child(view.agent_panel().clone())
}

/// Renders the compact-tier agent drawer over a scrim that blocks clicks underneath.
pub fn render_agent_overlay(
    view: &MainWindow,
    window: &mut Window,
    cx: &mut Context<MainWindow>,
) -> impl IntoElement {
    let overlay_color = cx.theme().overlay;
    let width = f32::from(window.viewport_size().width);
    let panel_width = AGENT_PANEL_DEFAULT_WIDTH.min((width - 48.0).max(AGENT_PANEL_MIN_WIDTH));
    div()
        .id("agent-overlay-layer")
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .justify_end()
        .bg(overlay_color)
        .on_click(cx.listener(|this, _, window, cx| {
            this.close_overlay(window, cx);
        }))
        .child(
            div()
                .id("agent-overlay-panel")
                .w(px(panel_width))
                .h_full()
                .occlude()
                .on_click(|_, _, cx| {
                    cx.stop_propagation();
                })
                .child(render_agent_panel(view, window, cx)),
        )
}
