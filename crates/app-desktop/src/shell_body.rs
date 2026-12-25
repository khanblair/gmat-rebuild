//! Body of the main window: the left panel, the center column and the docked or overlaid agent
//! panel, each a rounded panel on the ground color. The resize handles sit in the gaps.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, Context, IntoElement, ParentElement, Styled, Window,
    base::{
        ResizeHandleContext, ResizeHandleRenderer, ResizeHandleState, h_resizable, resizable_panel,
        v_resizable,
    },
    component::{ActiveTheme as _, v_flex},
    div, px,
};
use ui::kit::panel;
use ui::tokens::{
    AGENT_PANEL_DEFAULT_WIDTH, AGENT_PANEL_MAX_WIDTH, AGENT_PANEL_MIN_WIDTH,
    LEFT_PANEL_DEFAULT_WIDTH, LEFT_PANEL_MAX_WIDTH, LEFT_PANEL_MIN_WIDTH, MESSAGES_HEADER_HEIGHT,
    MESSAGES_PANEL_DEFAULT_HEIGHT, MESSAGES_PANEL_MAX_HEIGHT, MESSAGES_PANEL_MIN_HEIGHT, PANEL_GAP,
    WindowTier,
};

use crate::panels::{
    agent_panel::{render_agent_overlay, render_agent_panel},
    left_panel::render_left_panel,
    messages_panel::render_messages_panel,
    work_area::render_work_area,
};
use crate::shell::{CompactSide, MainWindow};

/// Each side of a split keeps this much of the gap between two panels, so the resize handle
/// sits in the middle of the gap.
const HALF_GAP: f32 = PANEL_GAP / 2.0;

/// Nothing at rest; a short bar in the gap while the pointer is on the divider.
fn handle_appearance() -> ResizeHandleRenderer {
    Rc::new(
        |handle: &ResizeHandleContext, _: &mut Window, cx: &mut App| {
            Some(render_handle(handle, cx))
        },
    )
}

fn render_handle(handle: &ResizeHandleContext, cx: &App) -> AnyElement {
    let horizontal = handle.axis() == gpui_kit::Axis::Horizontal;
    let shown = match handle.state() {
        ResizeHandleState::Idle => 0.0,
        ResizeHandleState::Hovered => 0.35,
        ResizeHandleState::Pressed => 0.6,
        ResizeHandleState::Dragging => 0.9,
    };
    let bar = div()
        .flex_none()
        .rounded(px(2.0))
        .bg(cx.theme().primary.opacity(shown));
    let line = div().flex().items_center().justify_center();
    if horizontal {
        line.w(px(1.0))
            .h_full()
            .child(bar.w(px(3.0)).h(px(32.0)))
            .into_any_element()
    } else {
        line.h(px(1.0))
            .w_full()
            .child(bar.h(px(3.0)).w(px(32.0)))
            .into_any_element()
    }
}

impl MainWindow {
    /// The work area over Messages. `beside` says which side panels are docked next to it; only
    /// those sides keep half a gap, because the body's padding already is the outer edge. In the
    /// compact tier the open agent panel lies over this column, and the outline stays beside it.
    pub(crate) fn render_center(
        &mut self,
        beside: (bool, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let work = render_work_area(self, window, cx).into_any_element();
        let messages = render_messages_panel(self, window, cx).into_any_element();
        let work = panel(cx).size_full().child(work);
        let messages = panel(cx).size_full().child(messages);
        let side = |docked: bool| px(if docked { HALF_GAP } else { 0.0 });
        let column = || {
            let column = v_flex().size_full().min_h_0();
            column.pl(side(beside.0)).pr(side(beside.1))
        };

        if self.messages_visible && self.panel_state.messages_collapsed {
            return column()
                .gap(px(PANEL_GAP))
                .child(div().flex_1().min_h_0().child(work))
                .child(
                    div()
                        .flex_none()
                        .h(px(MESSAGES_HEADER_HEIGHT + 2.0))
                        .child(messages),
                )
                .into_any_element();
        }

        let messages_shown = self.messages_visible;
        let work = div()
            .size_full()
            .min_h_0()
            .pb(px(if messages_shown { HALF_GAP } else { 0.0 }))
            .child(work);
        column()
            .child(
                v_resizable("center-vertical-split")
                    .with_handle_appearance(handle_appearance())
                    .child(resizable_panel().child(work))
                    .child(
                        resizable_panel()
                            .size(px(MESSAGES_PANEL_DEFAULT_HEIGHT + HALF_GAP))
                            .size_range(
                                px(MESSAGES_PANEL_MIN_HEIGHT + HALF_GAP)
                                    ..px(MESSAGES_PANEL_MAX_HEIGHT + HALF_GAP),
                            )
                            .fixed()
                            .visible(messages_shown)
                            .child(div().size_full().pt(px(HALF_GAP)).child(messages)),
                    ),
            )
            .into_any_element()
    }

    pub(crate) fn render_body(
        &mut self,
        tier: WindowTier,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let compact = tier == WindowTier::Compact;
        let show_left = self.left_visible;
        let show_agent_docked = !compact && self.agent_visible;
        let show_agent_overlay = compact && self.compact_side == CompactSide::Agent;
        if self.agent_panel.read(cx).is_overlay() != compact {
            self.agent_panel.update(cx, |panel, cx| {
                panel.set_overlay(compact, cx);
            });
        }

        let left = render_left_panel(self, window, cx).into_any_element();
        let left = panel(cx).size_full().child(left);
        let agent = render_agent_panel(self, window, cx).into_any_element();
        let agent = panel(cx).size_full().child(agent);
        let center = self.render_center((show_left, show_agent_docked), window, cx);
        let overlay = show_agent_overlay.then(|| render_agent_overlay(self, window, cx));
        let center = div().relative().size_full().child(center).children(overlay);

        // The outer 8 px is the body's padding, so an outer column has no half gap there.
        let row = h_resizable("main-horizontal-split")
            .with_handle_appearance(handle_appearance())
            .child(
                resizable_panel()
                    .size(px(LEFT_PANEL_DEFAULT_WIDTH + HALF_GAP))
                    .size_range(
                        px(LEFT_PANEL_MIN_WIDTH + HALF_GAP)..px(LEFT_PANEL_MAX_WIDTH + HALF_GAP),
                    )
                    .fixed()
                    .visible(show_left)
                    .child(div().size_full().pr(px(HALF_GAP)).child(left)),
            )
            .child(resizable_panel().child(center))
            .child(
                resizable_panel()
                    .size(px(AGENT_PANEL_DEFAULT_WIDTH + HALF_GAP))
                    .size_range(
                        px(AGENT_PANEL_MIN_WIDTH + HALF_GAP)..px(AGENT_PANEL_MAX_WIDTH + HALF_GAP),
                    )
                    .fixed()
                    .visible(show_agent_docked)
                    .child(div().size_full().pl(px(HALF_GAP)).child(agent)),
            );

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .px(px(PANEL_GAP))
            .child(row)
    }
}
