//! Body of the main window: the left panel, the center column and the docked or overlaid agent
//! panel. Moved here from `shell.rs` to keep that file within its line limit.

use gpui_kit::{
    Context, IntoElement, ParentElement, Styled, Window,
    component::{h_resizable, resizable_panel, v_resizable},
    div, px,
};
use ui::tokens::{
    AGENT_PANEL_DEFAULT_WIDTH, AGENT_PANEL_MAX_WIDTH, AGENT_PANEL_MIN_WIDTH,
    LEFT_PANEL_DEFAULT_WIDTH, LEFT_PANEL_MAX_WIDTH, LEFT_PANEL_MIN_WIDTH,
    MESSAGES_PANEL_DEFAULT_HEIGHT, MESSAGES_PANEL_MAX_HEIGHT, MESSAGES_PANEL_MIN_HEIGHT,
    WindowTier,
};

use crate::panels::{
    agent_panel::{render_agent_overlay, render_agent_panel},
    left_panel::render_left_panel,
    messages_panel::render_messages_panel,
    work_area::render_work_area,
};
use crate::shell::{CompactSide, MainWindow};

impl MainWindow {
    pub(crate) fn render_center(
        &mut self,
        wide: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let work = render_work_area(self, wide, window, cx);
        let messages = render_messages_panel(self, window, cx);

        v_resizable("center-vertical-split")
            .child(resizable_panel().child(work))
            .child(
                resizable_panel()
                    .size(px(MESSAGES_PANEL_DEFAULT_HEIGHT))
                    .size_range(px(MESSAGES_PANEL_MIN_HEIGHT)..px(MESSAGES_PANEL_MAX_HEIGHT))
                    .fixed()
                    .visible(self.messages_visible)
                    .child(messages),
            )
    }

    pub(crate) fn render_body(
        &mut self,
        tier: WindowTier,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let compact = tier == WindowTier::Compact;
        let wide = tier == WindowTier::Wide;
        let show_left = if compact {
            self.compact_side == CompactSide::Left
        } else {
            self.left_visible
        };
        let show_agent_docked = !compact && self.agent_visible;
        let show_agent_overlay = compact && self.compact_side == CompactSide::Agent;
        if self.agent_panel.read(cx).is_overlay() != compact {
            self.agent_panel.update(cx, |panel, cx| {
                panel.set_overlay(compact, cx);
            });
        }

        let row = h_resizable("main-horizontal-split")
            .child(
                resizable_panel()
                    .size(px(LEFT_PANEL_DEFAULT_WIDTH))
                    .size_range(px(LEFT_PANEL_MIN_WIDTH)..px(LEFT_PANEL_MAX_WIDTH))
                    .fixed()
                    .visible(show_left)
                    .child(render_left_panel(self, compact, window, cx)),
            )
            .child(resizable_panel().child(self.render_center(wide, window, cx)))
            .child(
                resizable_panel()
                    .size(px(AGENT_PANEL_DEFAULT_WIDTH))
                    .size_range(px(AGENT_PANEL_MIN_WIDTH)..px(AGENT_PANEL_MAX_WIDTH))
                    .fixed()
                    .visible(show_agent_docked)
                    .child(render_agent_panel(self, window, cx)),
            );

        let overlay = show_agent_overlay.then(|| render_agent_overlay(self, window, cx));
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(row)
            .children(overlay)
    }
}
