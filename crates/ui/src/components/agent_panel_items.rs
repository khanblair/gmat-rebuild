//! Row builders for `AgentPanel`: tool calls, approvals, questions, and streamed reasoning.

use gpui_kit::{AppContext as _, Context};

use super::agent_panel::AgentPanel;
use crate::components::{
    agent_conversation_model::ConversationItem,
    agent_model::{AgentEntry, AgentPanelEvent, ApprovalCardEvent, ToolCallRowEvent},
    agent_panel_rows::{
        AgentConversationRow, AgentEntryView, prepare_agent_text, prepare_end_line,
        prepare_user_message,
    },
    approval_card::ApprovalCard,
    plan_card::PlanCard,
    plan_model::{PlanCardEvent, PlanRequest},
    thinking_row::{ThinkingRow, ThinkingRowEvent},
    tool_call_row::ToolCallRow,
};

impl AgentPanel {
    pub(super) fn push_entry(&mut self, entry: AgentEntry, cx: &mut Context<Self>) {
        match entry {
            AgentEntry::ToolCall(item) => {
                self.push_conversation_item(ConversationItem::ToolCall(item), cx)
            }
            AgentEntry::Approval(request) => {
                self.push_conversation_item(ConversationItem::Approval(request), cx)
            }
        }
    }

    fn push_tool_call(
        &mut self,
        item: crate::components::agent_model::ToolCallItem,
        cx: &mut Context<Self>,
    ) {
        let row_ix = self.rows.len();
        let row = cx.new(|cx| ToolCallRow::new(item, cx));
        let scroller = self.scroller_state.clone();
        let sub = cx.subscribe(&row, move |_, _, event, cx| match event {
            ToolCallRowEvent::ToggleExpanded { id } => {
                scroller.update(cx, |s, cx| s.remeasure_items(row_ix..row_ix + 1, cx));
                cx.emit(AgentPanelEvent::ToggleToolCall { id: id.clone() });
            }
            ToolCallRowEvent::UndoRequested {
                id,
                path,
                after_digest,
            } => cx.emit(AgentPanelEvent::UndoEdit {
                id: id.clone(),
                path: path.clone(),
                after_digest: after_digest.clone(),
            }),
        });
        self.rows.push(AgentConversationRow::ToolCall(row.clone()));
        self.entry_views.push(AgentEntryView::ToolCall(row));
        self.row_subs.push(sub);
    }

    fn push_approval(
        &mut self,
        request: crate::components::agent_model::ApprovalRequest,
        cx: &mut Context<Self>,
    ) {
        let card = cx.new(|cx| ApprovalCard::new(request, cx));
        let sub = cx.subscribe(&card, |_, _, event, cx| {
            let panel_event = match event {
                ApprovalCardEvent::Decision { id, decision } => AgentPanelEvent::ApprovalAction {
                    id: id.clone(),
                    decision: *decision,
                },
                ApprovalCardEvent::Undo {
                    id,
                    path,
                    after_digest,
                } => AgentPanelEvent::UndoEdit {
                    id: id.clone(),
                    path: path.clone(),
                    after_digest: after_digest.clone(),
                },
            };
            cx.emit(panel_event);
        });
        self.rows.push(AgentConversationRow::Approval(card.clone()));
        self.entry_views.push(AgentEntryView::Approval(card));
        self.row_subs.push(sub);
    }

    fn push_plan(&mut self, request: PlanRequest, cx: &mut Context<Self>) {
        let card = cx.new(|cx| PlanCard::new(request, cx));
        let sub = cx.subscribe(&card, |_, _, event, cx| {
            let panel_event = match event {
                PlanCardEvent::Approve { id } => AgentPanelEvent::PlanAnswered {
                    id: id.clone(),
                    approved: true,
                },
                PlanCardEvent::KeepPlanning { id } => AgentPanelEvent::PlanAnswered {
                    id: id.clone(),
                    approved: false,
                },
            };
            cx.emit(panel_event);
        });
        self.rows.push(AgentConversationRow::Plan(card));
        self.row_subs.push(sub);
    }

    pub(super) fn push_conversation_item(
        &mut self,
        item: ConversationItem,
        cx: &mut Context<Self>,
    ) {
        match item {
            ConversationItem::UserMessage { id, text } => {
                self.rows.push(prepare_user_message(id, text));
            }
            ConversationItem::Thinking { text, seconds, .. } => {
                self.push_thinking(text, cx);
                if let Some(AgentConversationRow::Thinking(row)) = self.rows.last() {
                    row.update(cx, |row, cx| row.set_seconds(seconds, cx));
                }
            }
            ConversationItem::AgentText { id, text } => {
                self.rows.push(prepare_agent_text(id, text));
            }
            ConversationItem::ToolCall(item) => self.push_tool_call(item, cx),
            ConversationItem::Approval(request) => self.push_approval(request, cx),
            ConversationItem::Plan(request) => self.push_plan(request, cx),
            ConversationItem::Question(request) => {
                self.rows.push(AgentConversationRow::Question {
                    request,
                    card: None,
                });
            }
            ConversationItem::EndLine { kind, detail } => {
                self.rows.push(prepare_end_line(kind, detail));
            }
        }
    }

    /// Adds a reasoning row. Clicking it opens or closes the text.
    pub(super) fn push_thinking(&mut self, text: String, cx: &mut Context<Self>) {
        let row_ix = self.rows.len();
        let row = cx.new(|cx| ThinkingRow::new(text, cx));
        let scroller = self.scroller_state.clone();
        let sub = cx.subscribe(&row, move |_, _, event, cx| {
            let ThinkingRowEvent::ToggleExpanded = event;
            scroller.update(cx, |s, cx| s.remeasure_items(row_ix..row_ix + 1, cx));
        });
        self.rows.push(AgentConversationRow::Thinking(row));
        self.row_subs.push(sub);
    }

    /// Appends streamed reasoning to the trailing thinking row, or starts a new one.
    pub fn append_thinking(&mut self, delta: &str, cx: &mut Context<Self>) {
        if let Some(AgentConversationRow::Thinking(row)) = self.rows.last() {
            let row = row.clone();
            let last = self.rows.len() - 1;
            row.update(cx, |row, cx| row.append(delta, cx));
            self.scroller_state
                .update(cx, |s, cx| s.remeasure_items(last..last + 1, cx));
            return;
        }
        self.push_thinking(delta.to_owned(), cx);
        self.scroller_state.update(cx, |s, cx| s.append(1, cx));
        cx.notify();
    }
}
