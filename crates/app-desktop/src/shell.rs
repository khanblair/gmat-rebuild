//! Main desktop window shell assembling all panels and handling window tiers.

use gpui_kit::{
    Context, FocusHandle, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement as _, Styled, Subscription, Window,
    component::{ActiveTheme as _, h_resizable, resizable_panel, v_flex, v_resizable},
    div, px,
};
use ui::tokens::{
    AGENT_PANEL_DEFAULT_WIDTH, AGENT_PANEL_MAX_WIDTH, AGENT_PANEL_MIN_WIDTH,
    LEFT_PANEL_DEFAULT_WIDTH, LEFT_PANEL_MAX_WIDTH, LEFT_PANEL_MIN_WIDTH,
    MESSAGES_PANEL_DEFAULT_HEIGHT, MESSAGES_PANEL_MAX_HEIGHT, MESSAGES_PANEL_MIN_HEIGHT,
    WindowTier,
};

use crate::{
    actions::{
        CloseOverlay, FocusAgentPanel, FocusLeftPanel, FocusMessagesPanel, FocusWorkArea, NextTab,
        PrevTab, Quit, ToggleAgentPanel, ToggleLeftPanel, ToggleMessagesPanel,
    },
    panels::{
        agent_panel::render_agent_panel,
        left_panel::render_left_panel,
        messages_panel::render_messages_panel,
        status_bar::render_status_bar,
        toolbar::render_toolbar,
        work_area::{WorkTab, render_work_area},
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CompactSide {
    None,
    Left,
    Agent,
}

/// Root view of the desktop application.
pub struct MainWindow {
    left_visible: bool,
    agent_visible: bool,
    messages_visible: bool,
    compact_side: CompactSide,
    active_tab: WorkTab,
    notice: Option<&'static str>,
    last_tier: WindowTier,
    left_focus: FocusHandle,
    work_focus: FocusHandle,
    agent_focus: FocusHandle,
    messages_focus: FocusHandle,
    _appearance_sub: Subscription,
}

impl MainWindow {
    /// Creates the main window state and subscribes to system appearance changes.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        ui::sync_system_theme(Some(window), cx);
        let appearance_sub = window.observe_window_appearance(|window, cx| {
            ui::sync_system_theme(Some(window), cx);
        });
        let tier = WindowTier::from_width(f32::from(window.viewport_size().width));
        Self {
            left_visible: true,
            agent_visible: true,
            messages_visible: true,
            compact_side: CompactSide::None,
            active_tab: WorkTab::Script,
            notice: None,
            last_tier: tier,
            left_focus: cx.focus_handle(),
            work_focus: cx.focus_handle(),
            agent_focus: cx.focus_handle(),
            messages_focus: cx.focus_handle(),
            _appearance_sub: appearance_sub,
        }
    }

    pub fn left_panel_open(&self) -> bool {
        if self.last_tier == WindowTier::Compact {
            self.compact_side == CompactSide::Left
        } else {
            self.left_visible
        }
    }

    pub fn agent_panel_open(&self) -> bool {
        if self.last_tier == WindowTier::Compact {
            self.compact_side == CompactSide::Agent
        } else {
            self.agent_visible
        }
    }

    pub fn messages_visible(&self) -> bool {
        self.messages_visible
    }

    pub fn active_tab(&self) -> WorkTab {
        self.active_tab
    }

    pub fn notice(&self) -> Option<&'static str> {
        self.notice
    }

    pub fn left_focus(&self) -> &FocusHandle {
        &self.left_focus
    }

    pub fn work_focus(&self) -> &FocusHandle {
        &self.work_focus
    }

    pub fn agent_focus(&self) -> &FocusHandle {
        &self.agent_focus
    }

    pub fn messages_focus(&self) -> &FocusHandle {
        &self.messages_focus
    }

    pub fn set_notice(&mut self, message: &'static str, cx: &mut Context<Self>) {
        self.notice = Some(message);
        cx.notify();
    }

    pub fn set_active_tab(&mut self, tab: WorkTab, cx: &mut Context<Self>) {
        self.active_tab = tab;
        cx.notify();
    }

    pub fn toggle_left_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tier = WindowTier::from_width(f32::from(window.viewport_size().width));
        if tier == WindowTier::Compact {
            self.compact_side = if self.compact_side == CompactSide::Left {
                self.work_focus.focus(window, cx);
                CompactSide::None
            } else {
                self.left_focus.focus(window, cx);
                CompactSide::Left
            };
        } else {
            self.left_visible = !self.left_visible;
            if self.left_visible {
                self.left_focus.focus(window, cx);
            } else {
                self.work_focus.focus(window, cx);
            }
        }
        cx.notify();
    }

    pub fn toggle_agent_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tier = WindowTier::from_width(f32::from(window.viewport_size().width));
        if tier == WindowTier::Compact {
            self.compact_side = if self.compact_side == CompactSide::Agent {
                self.work_focus.focus(window, cx);
                CompactSide::None
            } else {
                self.agent_focus.focus(window, cx);
                CompactSide::Agent
            };
        } else {
            self.agent_visible = !self.agent_visible;
            if self.agent_visible {
                self.agent_focus.focus(window, cx);
            } else {
                self.work_focus.focus(window, cx);
            }
        }
        cx.notify();
    }

    pub fn toggle_messages_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.messages_visible = !self.messages_visible;
        if self.messages_visible {
            self.messages_focus.focus(window, cx);
        } else {
            self.work_focus.focus(window, cx);
        }
        cx.notify();
    }

    pub fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.compact_side != CompactSide::None {
            self.compact_side = CompactSide::None;
            self.work_focus.focus(window, cx);
            cx.notify();
        }
    }

    fn focus_left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tier = WindowTier::from_width(f32::from(window.viewport_size().width));
        if tier == WindowTier::Compact {
            self.compact_side = CompactSide::Left;
        } else {
            self.left_visible = true;
        }
        self.left_focus.focus(window, cx);
        cx.notify();
    }

    fn focus_work(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.work_focus.focus(window, cx);
        cx.notify();
    }

    fn focus_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tier = WindowTier::from_width(f32::from(window.viewport_size().width));
        if tier == WindowTier::Compact {
            self.compact_side = CompactSide::Agent;
        } else {
            self.agent_visible = true;
        }
        self.agent_focus.focus(window, cx);
        cx.notify();
    }

    fn focus_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.messages_visible = true;
        self.messages_focus.focus(window, cx);
        cx.notify();
    }

    fn render_center(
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

    fn render_agent_overlay(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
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
                    .child(render_agent_panel(self, true, window, cx)),
            )
    }

    fn render_body(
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
                    .child(render_agent_panel(self, false, window, cx)),
            );

        let overlay = show_agent_overlay.then(|| self.render_agent_overlay(window, cx));
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(row)
            .children(overlay)
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tier = WindowTier::from_width(f32::from(window.viewport_size().width));
        self.last_tier = tier;
        let bg = cx.theme().background;
        let fg = cx.theme().foreground;

        v_flex()
            .id("main-window")
            .key_context("MainWindow")
            .size_full()
            .bg(bg)
            .text_color(fg)
            .on_action(cx.listener(|_, _: &Quit, _, cx| cx.quit()))
            .on_action(cx.listener(|this, _: &ToggleLeftPanel, window, cx| {
                this.toggle_left_panel(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleAgentPanel, window, cx| {
                this.toggle_agent_panel(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleMessagesPanel, window, cx| {
                this.toggle_messages_panel(window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusLeftPanel, window, cx| {
                this.focus_left(window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusWorkArea, window, cx| {
                this.focus_work(window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusAgentPanel, window, cx| {
                this.focus_agent(window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusMessagesPanel, window, cx| {
                this.focus_messages(window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| {
                this.set_active_tab(this.active_tab.next(), cx);
            }))
            .on_action(cx.listener(|this, _: &PrevTab, _, cx| {
                this.set_active_tab(this.active_tab.prev(), cx);
            }))
            .on_action(cx.listener(|this, _: &CloseOverlay, window, cx| {
                this.close_overlay(window, cx);
            }))
            .child(render_toolbar(self, window, cx))
            .child(self.render_body(tier, window, cx))
            .child(render_status_bar(self, tier, window, cx))
    }
}
