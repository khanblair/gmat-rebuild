//! The agent conversation as plain data: what the panel shows and what the next turn sends.
//!
//! No gpui here. The window owns one `AgentChat`, feeds it session events, and renders
//! `to_state()` into the panel. Every change is applied on the interface thread, and events
//! for an older session are dropped by the caller before they reach this type.

use agent::{AskRequest, EndReason, PROPOSE_PLAN_TOOL, SessionEvent, SessionState};
use providers::Message;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use ui::components::{
    AgentConversationState, AgentTurnState, ApprovalDecision, ApprovalRequest, ApprovalState,
    ConversationItem, PermissionMode, PlanRequest, PlanStatus, QuestionAnswer, QuestionOption,
    QuestionRequest, QuestionStatus, ToolCallState, TurnEnd, push_thinking_text,
};

#[path = "agent_chat_map.rs"]
mod map;
#[cfg(test)]
pub use map::finding_line;
pub use map::{approval_card, core_mode, core_thinking, panel_risk, panel_thinking};
use map::{running_tool, turn_end};

/// Shown on a tool row that had no result when the user stopped the turn.
pub const STOPPED_ROW_DETAIL: &str = "The turn was stopped before this action reported a result.";

/// The approval the panel is waiting on. Only this request id may be answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingApproval {
    pub request_id: String,
}

/// Conversation state for one window.
#[derive(Debug, Clone, Default)]
pub struct AgentChat {
    pub mode: PermissionMode,
    pub permissions: crate::agent_permissions::PermissionRowState,
    pub turn: AgentTurnState,
    pub items: Vec<ConversationItem>,
    /// History sent with the next message. Every tool call in it has a result.
    pub history: Vec<Message>,
    /// Tokens the providers reported for the sessions of this conversation. No estimates.
    pub reported_tokens: u64,
    pub pending: Option<PendingApproval>,
    /// Set while the session thread of the newest session is still running. It is cleared
    /// by that thread, even after the session was stopped, so a new send waits for it.
    pub worker: Option<Arc<AtomicBool>>,
    /// Which tool call each approval request belongs to, as (request id, call id).
    calls: Vec<(String, String)>,
    /// Calls whose request the user denied. Their rows read Refused, not Failed.
    refused_calls: Vec<String>,
    /// When the reasoning on the newest thinking row began, while it still grows.
    thinking_started: Option<Instant>,
    next_id: u64,
}

impl AgentChat {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ends the approval on screen as expired, because it can no longer be answered. Its
    /// card then has no live buttons.
    pub fn withdraw_pending(&mut self) {
        self.end_pending(ApprovalState::Expired);
    }

    fn end_pending(&mut self, state: ApprovalState) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        for item in &mut self.items {
            if let ConversationItem::Approval(card) = item
                && card.id == pending.request_id
                && card.state == ApprovalState::Pending
            {
                card.state = state;
            }
        }
    }

    /// The user stopped the turn. Rows that have no result are marked stopped, the open card
    /// expires and a "stopped" line ends the turn. `keep_card` leaves the card on screen,
    /// because it belongs to another client and not to this turn.
    pub fn stop(&mut self, keep_card: bool) {
        self.close_thinking();
        if !keep_card {
            self.end_pending(ApprovalState::ExpiredByStop);
        }
        self.withdraw_question();
        if !self.is_busy() {
            return;
        }
        self.expire_plans();
        for item in &mut self.items {
            if let ConversationItem::ToolCall(row) = item
                && row.state == ToolCallState::Running
            {
                row.state = ToolCallState::Stopped;
                row.detail = Some(STOPPED_ROW_DETAIL.to_owned());
            }
        }
        self.items.push(ConversationItem::EndLine {
            kind: TurnEnd::Stopped,
            detail: None,
        });
        self.turn = AgentTurnState::Ended(TurnEnd::Stopped);
    }

    /// True while a session is live. A second send is refused.
    pub fn is_busy(&self) -> bool {
        self.turn.is_running()
    }

    /// The request id of the approval on screen, if any.
    pub fn pending_id(&self) -> Option<&str> {
        self.pending
            .as_ref()
            .map(|pending| pending.request_id.as_str())
    }

    /// The tool call of each approval request, as (request id, call id).
    /// The action the card of request `id` asks about.
    pub fn approval_action(&self, id: &str) -> Option<&str> {
        self.items.iter().find_map(|item| match item {
            ConversationItem::Approval(request) if request.id == id => {
                Some(request.action.as_str())
            }
            _ => None,
        })
    }

    pub fn approval_calls(&self) -> &[(String, String)] {
        &self.calls
    }

    /// Clears the conversation and history. The mode stays as the user set it.
    pub fn clear(&mut self) {
        self.turn = AgentTurnState::Idle;
        self.items.clear();
        self.history.clear();
        self.reported_tokens = 0;
        self.pending = None;
        self.calls.clear();
        self.refused_calls.clear();
        self.thinking_started = None;
    }

    /// Adds a user message and starts a turn. The caller checks mission and provider first.
    pub fn begin_turn(&mut self, text: &str) {
        self.close_thinking();
        let id = self.fresh_id("user");
        self.items.push(ConversationItem::UserMessage {
            id,
            text: text.to_owned(),
        });
        self.expire_plans();
        self.turn = AgentTurnState::Streaming;
    }

    /// Prepares to send the last message again after a failed turn, and returns its text.
    /// A history that already ends with that message loses it, so it is not sent twice.
    pub fn take_retry_text(&mut self) -> Option<String> {
        if self.turn != AgentTurnState::Ended(TurnEnd::Error) {
            return None;
        }
        let text = self.items.iter().rev().find_map(|item| match item {
            ConversationItem::UserMessage { text, .. } => Some(text.clone()),
            _ => None,
        })?;
        if matches!(self.history.last(), Some(Message::User(last)) if *last == text) {
            self.history.pop();
        }
        Some(text)
    }

    /// Shows the plan of a `propose_plan` call as a card. The card's id is the call's id, so a
    /// failed call can end it. Older open cards end here, because the new plan replaces theirs.
    fn show_plan_card(&mut self, call_id: &str, text: Option<&str>) {
        let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
            return;
        };
        self.expire_plans();
        self.items.push(ConversationItem::Plan(PlanRequest {
            id: call_id.to_owned(),
            text: text.to_owned(),
            status: PlanStatus::Waiting,
        }));
    }

    /// Records the user's answer on an open plan card. Returns `false` when the card is not
    /// open, so the answer is not sent to the session.
    pub fn answer_plan(&mut self, id: &str, status: PlanStatus) -> bool {
        for item in &mut self.items {
            if let ConversationItem::Plan(request) = item
                && request.id == id
                && request.status.is_open()
            {
                request.status = status;
                return true;
            }
        }
        false
    }

    pub fn expire_plan_answer(&mut self, id: &str) {
        for item in &mut self.items {
            if let ConversationItem::Plan(request) = item
                && request.id == id
            {
                request.status = PlanStatus::Expired;
            }
        }
    }

    pub fn plan_text(&self, id: &str) -> Option<&str> {
        self.items.iter().find_map(|item| match item {
            ConversationItem::Plan(request) if request.id == id && request.status.is_open() => {
                Some(request.text.as_str())
            }
            _ => None,
        })
    }

    /// Ends every open plan card, because its plan or its mode is no longer the one shown.
    pub fn expire_plans(&mut self) {
        for item in &mut self.items {
            if let ConversationItem::Plan(request) = item
                && request.status.is_open()
            {
                request.status = PlanStatus::Expired;
            }
        }
    }

    /// Shows a line that is not part of the conversation history, such as "open a mission".
    pub fn notice(&mut self, text: &str) {
        self.push_line(TurnEnd::Notice, text);
    }

    fn push_line(&mut self, kind: TurnEnd, text: &str) {
        self.items.push(ConversationItem::EndLine {
            kind,
            detail: Some(text.to_owned()),
        });
    }

    /// Ends a turn that never started a session, such as a missing provider.
    pub fn fail_turn(&mut self, text: &str) {
        self.push_line(TurnEnd::Error, text);
        self.turn = AgentTurnState::Ended(TurnEnd::Error);
    }

    /// Applies one session event to the items, turn and pending approval.
    pub fn apply(&mut self, event: SessionEvent) {
        if !matches!(
            event,
            SessionEvent::StateChanged(_) | SessionEvent::ReasoningDelta(_)
        ) {
            self.close_thinking();
        }
        match event {
            SessionEvent::StateChanged(state) => self.set_state(state),
            SessionEvent::TextDelta(delta) => self.push_text(&delta),
            SessionEvent::ReasoningDelta(delta) => self.push_thinking(&delta),
            SessionEvent::ToolStarted {
                id,
                name,
                arguments,
            } => {
                if name == PROPOSE_PLAN_TOOL {
                    self.show_plan_card(&id, arguments.get("plan").and_then(|plan| plan.as_str()));
                }
                self.items.push(ConversationItem::ToolCall(running_tool(
                    id, name, &arguments,
                )));
            }
            SessionEvent::ApprovalNeeded {
                request_id,
                call_id,
            } => {
                self.calls.push((request_id.clone(), call_id));
                self.pending = Some(PendingApproval { request_id });
            }
            SessionEvent::QuestionAsked { call_id, request } => {
                self.show_question(call_id, request);
            }
            SessionEvent::ToolFinished {
                id,
                is_error,
                content,
                ..
            } => self.finish_tool(&id, is_error, content),
            SessionEvent::Ended(reason) => self.end(&reason),
        }
    }

    /// Stores the history the session left behind, so the next message carries it.
    pub fn keep_history(&mut self, messages: Vec<Message>) {
        self.history = messages;
    }

    /// Records the answer to the pending approval. Returns `false` if `id` is not the request on screen.
    pub fn answer(&mut self, id: &str, decision: ApprovalDecision) -> bool {
        if self.pending_id() != Some(id) {
            return false;
        }
        self.pending = None;
        let state = match decision {
            ApprovalDecision::Allow => ApprovalState::Allowed,
            ApprovalDecision::AllowEditsForSession => ApprovalState::AllowedForSession,
            ApprovalDecision::Refuse => ApprovalState::Refused,
        };
        if decision == ApprovalDecision::Refuse {
            let denied = self.calls.iter().filter(|(request, _)| request == id);
            self.refused_calls
                .extend(denied.map(|(_, call)| call.clone()));
        }
        for item in &mut self.items {
            if let ConversationItem::Approval(request) = item
                && request.id == id
            {
                request.state = state;
            }
        }
        true
    }

    /// Shows the approval card for a request the session is waiting on.
    pub fn show_approval(&mut self, request: ApprovalRequest) {
        self.items.push(ConversationItem::Approval(request));
    }

    /// Shows a question card for a call the session is waiting on.
    fn show_question(&mut self, call_id: String, request: AskRequest) {
        let options = request
            .options
            .into_iter()
            .map(|option| QuestionOption {
                label: option.label,
                description: option.description,
            })
            .collect();
        self.items.push(ConversationItem::Question(QuestionRequest {
            id: call_id,
            question: request.question,
            options,
            multi_select: request.multi_select,
            status: QuestionStatus::Open,
        }));
    }

    /// Records the user's answer on an open question card. Returns `false` when the card
    /// is not open, for example because its turn has ended.
    pub fn answer_question(&mut self, id: &str, answer: &QuestionAnswer) -> bool {
        for item in &mut self.items {
            if let ConversationItem::Question(request) = item
                && request.id == id
                && request.is_open()
            {
                request.status = QuestionStatus::Answered(answer.clone());
                return true;
            }
        }
        false
    }

    /// Ends every open question card, because its turn can no longer be answered.
    pub fn withdraw_question(&mut self) {
        for item in &mut self.items {
            if let ConversationItem::Question(request) = item
                && request.is_open()
            {
                request.status = QuestionStatus::Expired;
            }
        }
    }

    pub fn set_mode(&mut self, mode: PermissionMode) {
        self.mode = mode;
        self.expire_plans();
    }

    pub fn to_state(&self) -> AgentConversationState {
        AgentConversationState {
            mode: self.mode,
            turn_state: self.turn,
            items: self.items.clone(),
        }
    }

    fn fresh_id(&mut self, prefix: &str) -> String {
        self.next_id += 1;
        format!("{prefix}-{}", self.next_id)
    }

    fn set_state(&mut self, state: SessionState) {
        self.turn = match state {
            SessionState::Idle => AgentTurnState::Idle,
            SessionState::Streaming => AgentTurnState::Streaming,
            SessionState::AwaitingApproval => AgentTurnState::AwaitingApproval,
            SessionState::AwaitingAnswer => AgentTurnState::AwaitingAnswer,
            SessionState::RunningTool => AgentTurnState::RunningTool,
            SessionState::Ended(reason) => AgentTurnState::Ended(turn_end(&reason)),
        };
    }

    fn push_text(&mut self, delta: &str) {
        if let Some(ConversationItem::AgentText { text, .. }) = self.items.last_mut() {
            text.push_str(delta);
            return;
        }
        let id = self.fresh_id("agent");
        self.items.push(ConversationItem::AgentText {
            id,
            text: delta.to_owned(),
        });
    }

    /// Adds streamed reasoning to the trailing thinking row. It is display only: it is not
    /// added to the history, so it is never sent back to a provider.
    fn push_thinking(&mut self, delta: &str) {
        if let Some(ConversationItem::Thinking { text, .. }) = self.items.last_mut() {
            push_thinking_text(text, delta);
            return;
        }
        let id = self.fresh_id("thinking");
        let mut text = String::new();
        push_thinking_text(&mut text, delta);
        self.thinking_started = Some(Instant::now());
        self.items.push(ConversationItem::Thinking {
            id,
            text,
            seconds: None,
        });
    }

    /// True while a thinking row is still being timed.
    pub fn is_thinking(&self) -> bool {
        self.thinking_started.is_some()
    }

    /// Writes the time taken on the thinking row, once the model has moved on.
    fn close_thinking(&mut self) {
        let Some(started) = self.thinking_started.take() else {
            return;
        };
        let spent = started.elapsed().as_secs();
        let row = self.items.iter_mut().rev().find_map(|item| match item {
            ConversationItem::Thinking { seconds, .. } => Some(seconds),
            _ => None,
        });
        if let Some(seconds) = row {
            *seconds = Some(spent);
        }
    }

    fn finish_tool(&mut self, id: &str, is_error: bool, content: String) {
        self.offer_undo(id, is_error, &content);
        let state = if !is_error {
            ToolCallState::Done
        } else if self.refused_calls.iter().any(|call| call == id) {
            ToolCallState::Refused
        } else {
            ToolCallState::Failed
        };
        for item in &mut self.items {
            if let ConversationItem::ToolCall(row) = item
                && row.id == id
            {
                row.state = state;
                row.detail = Some(content.clone());
            }
        }
        // A refused plan was never stored, so its card must not take an answer.
        for item in &mut self.items {
            if let ConversationItem::Plan(request) = item
                && is_error
                && request.id == id
            {
                request.status = PlanStatus::Expired;
            }
        }
    }

    fn end(&mut self, reason: &EndReason) {
        let kind = turn_end(reason);
        self.turn = AgentTurnState::Ended(kind);
        self.withdraw_pending();
        self.withdraw_question();
        let detail = match reason {
            EndReason::Done | EndReason::Stopped => None,
            other => Some(other.to_string()),
        };
        if detail.is_some() || kind != TurnEnd::Done {
            self.items.push(ConversationItem::EndLine { kind, detail });
        }
    }
}
