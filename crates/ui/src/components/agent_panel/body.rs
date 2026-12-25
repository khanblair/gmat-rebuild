//! The parts of `AgentPanel` between its header and its chat box: the empty state or the
//! conversation, and the Bypass banner. Also the tool call groups and the text field's hint.

use std::{ops::Range, rc::Rc};

use gpui_kit::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, StyleRefinement, Styled, TestSupportExt as _, Window,
    component::{ActiveTheme as _, Theme, message_scroller::MessageScroller},
    div,
};

use super::{AgentPanel, AgentPanelEvent};
use crate::{
    components::{
        agent_conversation_model::{AgentTurnState, PermissionMode, TurnEnd},
        agent_model::UndoOffer,
        agent_panel_empty::{
            MissionContext, PickCallback, render_connect_state, render_suggestions,
        },
        agent_panel_header::render_bypass_banner,
        agent_panel_notes::ErrorActions,
        agent_panel_rows::{
            AgentConversationRow, CloseCallback, GroupHeader, RowContext, ToolGroup,
            render_conversation_row,
        },
        tool_words::group_summary,
    },
    kit::display_prefs,
};

impl AgentPanel {
    /// Sets the open mission's name and the questions to offer in an empty conversation. Each
    /// question must be true for that mission.
    pub fn set_mission_context(
        &mut self,
        name: Option<String>,
        suggestions: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        let mission = MissionContext { name, suggestions };
        if self.mission != mission {
            self.mission = mission;
            cx.notify();
        }
    }

    /// The questions offered in an empty conversation.
    pub fn suggestions(&self) -> &[String] {
        &self.mission.suggestions
    }

    /// Says which tool call each approval request belongs to, as (request id, call id). The
    /// card of an allowed edit then offers its Undo.
    pub fn set_approval_calls(&mut self, calls: Vec<(String, String)>) {
        self.approval_calls = calls;
    }

    /// Gives each approval card the undo offer of the tool call it allowed.
    pub(super) fn link_approval_undo(&mut self, cx: &mut Context<Self>) {
        for row in &self.rows {
            let AgentConversationRow::Approval(card) = row else {
                continue;
            };
            let request = &card.read(cx).request().id;
            let offer = self
                .approval_calls
                .iter()
                .find(|(approval, _)| approval == request)
                .and_then(|(_, call)| Some((call.clone(), self.undo_offer(call, cx)?)));
            card.update(cx, |card, cx| card.set_undo(offer, cx));
        }
    }

    /// The undo offer of the tool call `call`, while that row shows its button.
    fn undo_offer(&self, call: &str, cx: &App) -> Option<UndoOffer> {
        self.rows.iter().find_map(|row| {
            let AgentConversationRow::ToolCall(tool) = row else {
                return None;
            };
            let item = tool.read(cx).item();
            let offer = item.undo.clone()?;
            (item.id == call && offer.shows_button(item.state)).then_some(offer)
        })
    }

    /// Sends a suggestion, unless a turn is already running.
    fn send_suggestion(&mut self, text: String, cx: &mut Context<Self>) {
        if !self.turn_state.is_running() {
            cx.emit(AgentPanelEvent::SendMessage { text });
        }
    }

    /// The hint in the empty text field.
    fn placeholder(&self, cx: &App) -> String {
        match self.turn_state {
            AgentTurnState::AwaitingApproval | AgentTurnState::AwaitingAnswer => {
                return "Waiting for your answer on the card above".to_owned();
            }
            _ => {}
        }
        if self.mode(cx) == PermissionMode::Plan {
            return "Describe what you want. The agent plans first.".to_owned();
        }
        self.mission.title()
    }

    pub(super) fn sync_placeholder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.placeholder(cx);
        if self.placeholder_shown == wanted {
            return;
        }
        self.placeholder_shown.clone_from(&wanted);
        self.input_state
            .update(cx, |state, cx| state.set_placeholder(wanted, window, cx));
    }

    /// The Bypass banner, while that mode is on.
    pub(super) fn render_banner(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.mode(cx) != PermissionMode::Bypass {
            return None;
        }
        let panel = cx.entity().downgrade();
        let use_ask: CloseCallback = Rc::new(move |_, cx| {
            let _ = panel.update(cx, |this, cx| {
                this.mode_menu
                    .update(cx, |menu, cx| menu.set_mode(PermissionMode::Ask, cx));
                cx.emit(AgentPanelEvent::ModeChanged {
                    mode: PermissionMode::Ask,
                });
            });
        });
        Some(render_bypass_banner(use_ask, theme).into_any_element())
    }

    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        if !self.model_choice.has_provider() {
            return render_connect_state(self.on_open_settings.clone(), cx);
        }
        let panel = cx.entity().downgrade();
        let on_pick: PickCallback = Rc::new(move |text, _, cx| {
            let _ = panel.update(cx, |this, cx| this.send_suggestion(text, cx));
        });
        render_suggestions(&self.mission, on_pick, cx)
    }

    pub(super) fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.rows.is_empty() {
            return self.render_empty(cx);
        }

        let entity = cx.entity().clone();
        let rendered_indices = self.rendered_indices.clone();
        let scroller = MessageScroller::new(
            "agent-conversation-scroller",
            self.scroller_state.clone(),
            move |ix, _, cx| {
                rendered_indices.borrow_mut().insert(ix);
                let context = row_context(&entity, ix, cx);
                let theme = cx.theme().clone();
                let panel = entity.read(cx);
                render_conversation_row(ix, panel.rows.get(ix), context, &theme)
            },
        )
        // Each row brings its own gap, so grouped tool call rows can touch.
        .with_row_style(StyleRefinement::default().pb_0())
        .with_jump_button_label("Jump to latest")
        .size_full();

        div()
            .id("agent-entry-list")
            .test_support()
            .role(Role::List)
            .aria_label("Agent conversation")
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(scroller)
            .into_any_element()
    }

    /// The rows of the group of tool calls that holds row `ix`.
    fn group_range(&self, ix: usize) -> Range<usize> {
        let is_tool = |row: &AgentConversationRow| matches!(row, AgentConversationRow::ToolCall(_));
        if !self.rows.get(ix).is_some_and(is_tool) {
            return ix..ix;
        }
        let before = self.rows[..ix]
            .iter()
            .rev()
            .take_while(|r| is_tool(r))
            .count();
        let after = self.rows[ix..].iter().take_while(|r| is_tool(r)).count();
        ix - before..ix + after
    }

    /// The id of the first call of the group, which names it.
    fn group_id(&self, range: &Range<usize>, cx: &App) -> Option<String> {
        match self.rows.get(range.start)? {
            AgentConversationRow::ToolCall(row) => Some(row.read(cx).item().id.clone()),
            _ => None,
        }
    }

    /// Opens or closes a group. It stays so while the conversation is rebuilt.
    fn toggle_group(&mut self, id: String, range: Range<usize>, cx: &mut Context<Self>) {
        if !self.collapsed_groups.remove(&id) {
            self.collapsed_groups.insert(id);
        }
        self.scroller_state
            .update(cx, |s, cx| s.remeasure_items(range, cx));
        cx.notify();
    }
}

/// What row `ix` needs beyond its own data.
fn row_context(entity: &Entity<AgentPanel>, ix: usize, cx: &App) -> RowContext {
    RowContext {
        group: tool_group(entity, ix, cx),
        error_actions: error_actions(entity, ix, cx),
        hide_thinking: !display_prefs(cx).thinking_rows,
    }
}

/// Where row `ix` sits in its group of tool calls, with the heading for the first row.
fn tool_group(entity: &Entity<AgentPanel>, ix: usize, cx: &App) -> ToolGroup {
    let panel = entity.read(cx);
    let range = panel.group_range(ix);
    let Some(id) = panel.group_id(&range, cx) else {
        return ToolGroup::default();
    };
    let collapsed = panel.collapsed_groups.contains(&id);
    let header = (ix == range.start).then(|| {
        let calls = panel.rows[range.clone()]
            .iter()
            .filter_map(|row| match row {
                AgentConversationRow::ToolCall(row) => Some(row.read(cx).item()),
                _ => None,
            });
        let weak = entity.downgrade();
        let (toggle_id, toggle_range) = (id.clone(), range.clone());
        let on_toggle: CloseCallback = Rc::new(move |_, cx| {
            let _ = weak.update(cx, |this, cx| {
                this.toggle_group(toggle_id.clone(), toggle_range.clone(), cx);
            });
        });
        GroupHeader {
            id: id.clone(),
            summary: group_summary(calls),
            on_toggle,
        }
    });
    ToolGroup {
        joins_above: ix > range.start,
        joins_below: ix + 1 < range.end,
        collapsed,
        header,
    }
}

/// "Retry" and "Open Providers" for the error that ended the newest turn.
fn error_actions(entity: &Entity<AgentPanel>, ix: usize, cx: &App) -> Option<ErrorActions> {
    let panel = entity.read(cx);
    let newest = ix + 1 == panel.rows.len();
    let failed = panel.turn_state == AgentTurnState::Ended(TurnEnd::Error);
    let is_error = matches!(
        panel.rows.get(ix),
        Some(AgentConversationRow::EndLine {
            kind: TurnEnd::Error,
            ..
        })
    );
    if !(newest && failed && is_error) {
        return None;
    }
    let weak = entity.downgrade();
    let retry: CloseCallback = Rc::new(move |_, cx| {
        let _ = weak.update(cx, |_, cx| cx.emit(AgentPanelEvent::Retry));
    });
    Some(ErrorActions {
        retry,
        open_providers: panel.on_open_settings.clone(),
    })
}
