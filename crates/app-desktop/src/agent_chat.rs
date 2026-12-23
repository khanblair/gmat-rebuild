//! The agent conversation as plain data: what the panel shows and what the next turn sends.
//!
//! No gpui here. The window owns one `AgentChat`, feeds it session events, and renders
//! `to_state()` into the panel. Every change is applied on the interface thread, and events
//! for an older session are dropped by the caller before they reach this type.

use agent::{AskRequest, EndReason, PROPOSE_PLAN_TOOL, SessionEvent, SessionState};
use app_core::actions::PendingRequest;
use app_core::permissions::{PermissionMode as AppMode, RiskClass as AppRisk};
use app_core::run_check::RunFinding;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use providers::Message;
use ui::components::{
    AgentConversationState, AgentTurnState, ApprovalDecision, ApprovalRequest, ApprovalState,
    ConversationItem, DiffContent, PermissionMode, PlanRequest, PlanStatus, QuestionAnswer,
    QuestionOption, QuestionRequest, QuestionStatus, RiskClass, ThinkingEffort, ToolCallItem,
    ToolCallState, TurnEnd, push_thinking_text,
};

/// Lines shown from a pre-run check finding, so the card stays short.
const MAX_FINDINGS_SHOWN: usize = 5;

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
    next_id: u64,
}

impl AgentChat {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ends the approval on screen as refused, because it can no longer be answered. Its
    /// card then reads Refused instead of Pending, with no live buttons.
    pub fn withdraw_pending(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        for item in &mut self.items {
            if let ConversationItem::Approval(card) = item
                && card.id == pending.request_id
                && card.state == ApprovalState::Pending
            {
                card.state = ApprovalState::Refused;
            }
        }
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

    /// Clears the conversation and history. The mode stays as the user set it.
    pub fn clear(&mut self) {
        self.turn = AgentTurnState::Idle;
        self.items.clear();
        self.history.clear();
        self.reported_tokens = 0;
        self.pending = None;
    }

    /// Adds a user message and starts a turn. The caller checks mission and provider first.
    pub fn begin_turn(&mut self, text: &str) {
        let id = self.fresh_id("user");
        self.items.push(ConversationItem::UserMessage {
            id,
            text: text.to_owned(),
        });
        self.expire_plans();
        self.turn = AgentTurnState::Streaming;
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
        self.items.push(ConversationItem::EndLine {
            kind: TurnEnd::Error,
            detail: Some(text.to_owned()),
        });
    }

    /// Ends a turn that never started a session, such as a missing provider.
    pub fn fail_turn(&mut self, text: &str) {
        self.notice(text);
        self.turn = AgentTurnState::Ended(TurnEnd::Error);
    }

    /// Applies one session event to the items, turn and pending approval.
    pub fn apply(&mut self, event: SessionEvent) {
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
                self.items.push(ConversationItem::ToolCall(ToolCallItem {
                    id,
                    action: name.clone(),
                    target: String::new(),
                    state: ToolCallState::Running,
                    arguments: argument_pairs(&arguments),
                    detail: None,
                    diff: DiffContent::None,
                    expanded: false,
                    undo: None,
                }));
            }
            SessionEvent::ApprovalNeeded { request_id, .. } => {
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
        let is_current = self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.request_id == id);
        if !is_current {
            return false;
        }
        self.pending = None;
        let state = match decision {
            ApprovalDecision::Allow | ApprovalDecision::AllowEditsForSession => {
                ApprovalState::Allowed
            }
            ApprovalDecision::Refuse => ApprovalState::Refused,
        };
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
        self.items.push(ConversationItem::Thinking { id, text });
    }

    fn finish_tool(&mut self, id: &str, is_error: bool, content: String) {
        self.offer_undo(id, is_error, &content);
        let state = if is_error {
            ToolCallState::Failed
        } else {
            ToolCallState::Done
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

fn turn_end(reason: &EndReason) -> TurnEnd {
    match reason {
        EndReason::Done => TurnEnd::Done,
        EndReason::Stopped => TurnEnd::Stopped,
        EndReason::Limit(_) | EndReason::Error(_) => TurnEnd::Error,
    }
}

/// Turns the arguments object into name and value pairs. Values are shown as JSON text.
fn argument_pairs(arguments: &serde_json::Value) -> Vec<(String, String)> {
    match arguments.as_object() {
        Some(map) => map
            .iter()
            .map(|(name, value)| (name.clone(), value.to_string()))
            .collect(),
        None => Vec::new(),
    }
}

/// Maps the app-core risk class to the panel's risk class.
pub fn panel_risk(risk: AppRisk) -> RiskClass {
    match risk {
        AppRisk::Read => RiskClass::Read,
        AppRisk::Edit => RiskClass::Edit,
        AppRisk::External => RiskClass::External,
        AppRisk::Forbidden => RiskClass::Forbidden,
    }
}

/// Maps the panel's thinking choice to the provider's choice.
pub fn core_thinking(effort: ThinkingEffort) -> providers::ThinkingEffort {
    match effort {
        ThinkingEffort::Default => providers::ThinkingEffort::Default,
        ThinkingEffort::Low => providers::ThinkingEffort::Low,
        ThinkingEffort::Medium => providers::ThinkingEffort::Medium,
        ThinkingEffort::High => providers::ThinkingEffort::High,
    }
}

/// Maps the provider's thinking choice to the panel's choice.
pub fn panel_thinking(effort: providers::ThinkingEffort) -> ThinkingEffort {
    match effort {
        providers::ThinkingEffort::Default => ThinkingEffort::Default,
        providers::ThinkingEffort::Low => ThinkingEffort::Low,
        providers::ThinkingEffort::Medium => ThinkingEffort::Medium,
        providers::ThinkingEffort::High => ThinkingEffort::High,
    }
}

/// Maps the panel's mode to the app-core permission mode.
pub fn core_mode(mode: PermissionMode) -> AppMode {
    match mode {
        PermissionMode::ReadOnly => AppMode::ReadOnly,
        PermissionMode::Ask => AppMode::Ask,
        PermissionMode::Auto => AppMode::Auto,
        PermissionMode::Plan => AppMode::Plan,
        PermissionMode::Bypass => AppMode::Bypass,
    }
}

/// One readable line for a pre-run check finding: its kind, what it is, and where.
pub fn finding_line(finding: &RunFinding) -> String {
    let mut line = format!("{}: {}", finding.kind, finding.name);
    if !finding.location.trim().is_empty() {
        line.push_str(&format!(" (at {})", finding.location));
    }
    line
}

/// Builds the approval card for a pending request. Pre-run check findings go into the
/// argument list, so the user sees them before deciding.
pub fn approval_card(request: &PendingRequest, risk: RiskClass) -> ApprovalRequest {
    let mut arguments = Vec::new();
    for finding in request.findings.iter().take(MAX_FINDINGS_SHOWN) {
        arguments.push(("Pre-run check".to_owned(), finding_line(finding)));
    }
    if request.findings.len() > MAX_FINDINGS_SHOWN {
        arguments.push((
            "Pre-run check".to_owned(),
            format!(
                "{} more findings",
                request.findings.len() - MAX_FINDINGS_SHOWN
            ),
        ));
    }
    if let Some(note) = &request.note {
        arguments.push(("Note".to_owned(), note.clone()));
    }
    let diff = if request.changes_files {
        DiffContent::Text {
            before: request.before.clone(),
            after: request.after.clone(),
        }
    } else {
        DiffContent::None
    };
    ApprovalRequest {
        id: request.id.clone(),
        action: request.action.clone(),
        changes_files: request.changes_files,
        files: request.files.clone(),
        arguments,
        diff,
        risk,
        state: ApprovalState::Pending,
        incomplete_reason: None,
    }
}
