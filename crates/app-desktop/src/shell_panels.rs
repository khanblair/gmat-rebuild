//! Which panels are open, and moving focus between them. The outline is docked at every width.
//! In the compact tier the agent panel opens over the work area.

use gpui_kit::{AppContext as _, Context, Entity, Window};
use ui::{
    components::{MessageList, MessageListState},
    tokens::WindowTier,
};

use crate::shell::{CompactSide, MainWindow};

impl MainWindow {
    pub fn left_panel_open(&self) -> bool {
        self.left_visible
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

    /// True in the compact tier, where the agent panel opens over the work area.
    pub(crate) fn is_compact(&self) -> bool {
        self.last_tier == WindowTier::Compact
    }

    pub(crate) fn dismiss_or_toggle_agent_with(
        window: &mut Window,
    ) -> impl FnOnce(&mut Self, &mut Context<Self>) + '_ {
        move |this, cx| {
            if this.last_tier == WindowTier::Compact {
                this.close_overlay(window, cx);
            } else {
                this.toggle_agent_panel(window, cx);
            }
        }
    }

    pub fn toggle_left_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.left_visible = !self.left_visible;
        if self.left_visible {
            self.left_focus.focus(window, cx);
        } else {
            self.work_focus.focus(window, cx);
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
            self.panel_state.messages_collapsed = false;
            self.messages_focus.focus(window, cx);
        } else {
            self.work_focus.focus(window, cx);
        }
        cx.notify();
    }

    pub fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.help.open {
            self.close_help(window, cx);
        } else if self.provider_settings_open {
            self.close_provider_settings(window, cx);
        } else if self.compact_side != CompactSide::None {
            self.compact_side = CompactSide::None;
            self.work_focus.focus(window, cx);
            cx.notify();
        }
    }

    pub(crate) fn focus_left(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.left_visible = true;
        self.left_focus.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn focus_work(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.work_focus.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn focus_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tier = WindowTier::from_width(f32::from(window.viewport_size().width));
        if tier == WindowTier::Compact {
            self.compact_side = CompactSide::Agent;
        } else {
            self.agent_visible = true;
        }
        self.agent_focus.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn focus_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.messages_visible = true;
        self.panel_state.messages_collapsed = false;
        self.messages_focus.focus(window, cx);
        cx.notify();
    }

    /// The message list of the panel, which draws the list's header itself.
    pub(crate) fn build_message_list(cx: &mut Context<Self>) -> Entity<MessageList> {
        let list = cx.new(|cx| {
            let mut list = MessageList::new(MessageListState::Empty, cx);
            list.set_header_outside();
            list
        });
        cx.observe(&list, |this, list, cx| {
            let streaming = matches!(list.read(cx).state(), MessageListState::Streaming(_));
            if streaming && !this.panel_state.messages_streaming {
                this.panel_state.messages_collapsed = false;
            }
            this.panel_state.messages_streaming = streaming;
            cx.notify();
        })
        .detach();
        list
    }

    /// Folds the Messages panel to its header, or opens it again.
    pub fn toggle_messages_collapsed(&mut self, cx: &mut Context<Self>) {
        self.panel_state.messages_collapsed = !self.panel_state.messages_collapsed;
        cx.notify();
    }

    pub fn messages_collapsed(&self) -> bool {
        self.panel_state.messages_collapsed
    }
}
