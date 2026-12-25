//! What the app and the chat box change in `AgentPanel`: the conversation, streamed text, the
//! turn state, and sending or stopping.

use gpui_kit::{Context, Window};

use super::{AgentPanel, AgentPanelEvent};
use crate::components::{
    agent_conversation_model::{AgentConversationState, AgentTurnState},
    agent_model::AgentPanelState,
    agent_panel_rows::AgentConversationRow,
    safe_text::escape_layout_text,
};

impl AgentPanel {
    /// Replaces only the tool call / approval entries (legacy setter kept for existing callers).
    pub fn set_entries_state(&mut self, state: AgentPanelState, cx: &mut Context<Self>) {
        self.clear_rows();
        if let AgentPanelState::Filled(entries) = state {
            for entry in entries {
                self.push_entry(entry, cx);
            }
        }
        let count = self.rows.len();
        self.scroller_state.update(cx, |s, cx| s.reset(count, cx));
        cx.notify();
    }

    /// Replaces the entire conversation state, permission mode, and turn state.
    pub fn set_conversation_state(
        &mut self,
        state: AgentConversationState,
        cx: &mut Context<Self>,
    ) {
        self.mode_menu
            .update(cx, |menu, cx| menu.set_mode(state.mode, cx));
        self.turn_state = state.turn_state;
        self.clear_rows();
        for item in state.items {
            self.push_conversation_item(item, cx);
        }
        self.link_approval_undo(cx);
        let count = self.rows.len();
        self.scroller_state.update(cx, |s, cx| {
            // A reset follows the tail again, so remember a place the user scrolled up to.
            let scrolled_up = !s.is_following_tail();
            let place = s.logical_scroll_top();
            s.reset(count, cx);
            if count == 0 {
                return;
            }
            if scrolled_up {
                s.scroll_to_offset(place, cx);
            } else {
                s.scroll_to_end(cx);
            }
        });
        cx.notify();
    }

    fn clear_rows(&mut self) {
        self.rows.clear();
        self.entry_views.clear();
        self.row_subs.clear();
    }

    /// Appends streaming text to the trailing agent text message, or starts a new one.
    pub fn append_agent_text(&mut self, delta: &str, cx: &mut Context<Self>) {
        if let Some(AgentConversationRow::AgentText { raw, escaped, .. }) = self.rows.last_mut() {
            raw.push_str(delta);
            *escaped = escape_layout_text(raw);
            let last = self.rows.len() - 1;
            self.scroller_state.update(cx, |s, cx| {
                s.remeasure_items(last..last + 1, cx);
            });
            cx.notify();
            return;
        }

        let id = format!("agent-stream-{}", self.next_message_id);
        self.next_message_id += 1;
        self.rows.push(AgentConversationRow::AgentText {
            id,
            raw: delta.to_owned(),
            escaped: escape_layout_text(delta),
        });
        self.scroller_state.update(cx, |s, cx| {
            s.append(1, cx);
        });
        cx.notify();
    }

    pub fn set_turn_state(&mut self, state: AgentTurnState, cx: &mut Context<Self>) {
        self.turn_state = state;
        cx.notify();
    }

    pub fn submit_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn_state.is_running() {
            return;
        }
        let raw = self.input_state.read(cx).value().to_string();
        if raw.trim().is_empty() {
            return;
        }
        self.input_state
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.emit(AgentPanelEvent::SendMessage { text: raw });
        cx.notify();
    }

    pub fn stop_turn(&mut self, cx: &mut Context<Self>) {
        if !self.turn_state.is_running() {
            return;
        }
        cx.emit(AgentPanelEvent::StopTurn);
        cx.notify();
    }
}
