//! Plain data models for agent tool call rows and approval cards.
use crate::components::{
    agent_conversation_model::PermissionMode,
    safe_text::{MAX_DIFF_BYTES, MAX_DIFF_LINE_BYTES, MAX_FIELD_BYTES},
};
use gpui_kit::{Hsla, assets::IconName as LucideIcon, component::Theme};
/// Risk class matching `docs/security.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskClass {
    Read,
    Edit,
    External,
    Forbidden,
}

impl RiskClass {
    pub fn label(self) -> &'static str {
        match self {
            Self::Read => "Read",
            Self::Edit => "Edit",
            Self::External => "External",
            Self::Forbidden => "Forbidden",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Read => "Read-only action inside the workspace",
            Self::Edit => "Reversible change inside the workspace",
            Self::External => "External action that asks every time",
            Self::Forbidden => "Forbidden action that cannot be allowed",
        }
    }

    pub fn icon(self) -> LucideIcon {
        match self {
            Self::Read => LucideIcon::FileText,
            Self::Edit => LucideIcon::FileText,
            Self::External => LucideIcon::TriangleAlert,
            Self::Forbidden => LucideIcon::CircleX,
        }
    }

    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Read => theme.muted_foreground,
            Self::Edit => theme.info,
            Self::External => theme.warning,
            Self::Forbidden => theme.danger,
        }
    }

    /// Only `edit` requests offer "Allow edits for this session".
    pub fn allows_session_grant(self) -> bool {
        matches!(self, Self::Edit)
    }

    /// Forbidden actions are refused in every permission mode.
    pub fn can_ever_be_allowed(self) -> bool {
        !matches!(self, Self::Forbidden)
    }
}
/// Execution state for one tool call row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCallState {
    Running,
    Done,
    Failed,
    /// The user denied the request, so the action did not run.
    Refused,
    /// The user stopped the turn before the action reported a result.
    Stopped,
}

impl ToolCallState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Done => "Done",
            Self::Failed => "Failed",
            Self::Refused => "Denied",
            Self::Stopped => "Stopped",
        }
    }

    pub fn icon(self) -> LucideIcon {
        match self {
            Self::Running => LucideIcon::Activity,
            Self::Done => LucideIcon::CircleCheck,
            Self::Failed => LucideIcon::CircleX,
            Self::Refused => LucideIcon::Slash,
            Self::Stopped => LucideIcon::Square,
        }
    }

    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Running => theme.primary,
            Self::Done => theme.success,
            Self::Failed => theme.warning,
            Self::Refused => theme.danger,
            Self::Stopped => theme.muted_foreground,
        }
    }
}
/// Diff payload attached to a tool call row or approval request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffContent {
    None,
    Text { before: String, after: String },
    Unavailable { reason: String },
}

/// Where the undo of one agent edit stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoStatus {
    /// The button can be used.
    Offered,
    /// The undo is running; the button is shown but disabled.
    Running,
    /// The file was put back to its state before the edit.
    Restored,
    /// The undo did not run. The reason is in words.
    Refused { reason: String },
}

/// The undo offer on a finished edit row: the file and the digest it had right after the edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoOffer {
    pub path: String,
    pub after_digest: String,
    pub status: UndoStatus,
}

impl UndoOffer {
    /// The button shows on a finished row while the offer is open or its undo is running.
    pub fn shows_button(&self, state: ToolCallState) -> bool {
        let open = matches!(self.status, UndoStatus::Offered | UndoStatus::Running);
        state == ToolCallState::Done && open
    }

    /// True only while the undo can still be started.
    pub fn button_enabled(&self) -> bool {
        self.status == UndoStatus::Offered
    }

    /// The result or the refusal in words, once the undo has run.
    pub fn message(&self) -> Option<String> {
        match &self.status {
            UndoStatus::Restored => Some(format!(
                "Restored {} to its state before this edit.",
                self.path
            )),
            UndoStatus::Refused { reason } => Some(format!("Undo refused: {reason}")),
            UndoStatus::Offered | UndoStatus::Running => None,
        }
    }
}

/// Plain data describing one tool call row in the agent panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCallItem {
    pub id: String,
    pub action: String,
    pub target: String,
    pub state: ToolCallState,
    pub arguments: Vec<(String, String)>,
    pub detail: Option<String>,
    pub diff: DiffContent,
    pub expanded: bool,
    /// Set only on the newest file edit that can still be undone.
    pub undo: Option<UndoOffer>,
}

/// Lifecycle state of an approval card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalState {
    Pending,
    Allowed,
    /// Allowed, and the user also allowed edits for the rest of the session.
    AllowedForSession,
    Refused,
    /// The request could no longer be answered, for example after a mode change.
    Expired,
    /// The user stopped the turn while the request was open.
    ExpiredByStop,
}

impl ApprovalState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "Pending approval",
            Self::Allowed => "Allowed",
            Self::AllowedForSession => "Allowed, and edits are allowed for this session",
            Self::Refused => "Denied",
            Self::Expired => "Expired",
            Self::ExpiredByStop => "Expired when you stopped the turn",
        }
    }

    /// True when the user allowed the request.
    pub fn is_allowed(self) -> bool {
        matches!(self, Self::Allowed | Self::AllowedForSession)
    }

    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            Self::Pending => theme.warning,
            Self::Allowed | Self::AllowedForSession => theme.success,
            Self::Refused | Self::Expired | Self::ExpiredByStop => theme.muted_foreground,
        }
    }
}

/// Event emitted when the user activates an approval card button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalDecision {
    Allow,
    AllowEditsForSession,
    Refuse,
}

/// Plain data describing one permission request in the agent panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRequest {
    pub id: String,
    pub action: String,
    pub changes_files: bool,
    pub files: Vec<String>,
    pub arguments: Vec<(String, String)>,
    pub diff: DiffContent,
    pub risk: RiskClass,
    pub state: ApprovalState,
    /// Set when any part of the request could not be shown in full.
    pub incomplete_reason: Option<String>,
}

fn non_empty_or(text: &str, fallback: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn diff_too_large_reason(before: &str, after: &str) -> Option<String> {
    if before.len().saturating_add(after.len()) > MAX_DIFF_BYTES {
        return Some("The diff is too large to show in full.".to_owned());
    }
    let has_long_line = before
        .split('\n')
        .chain(after.split('\n'))
        .any(|line| line.len() > MAX_DIFF_LINE_BYTES);
    if has_long_line {
        return Some("A line in the diff is too long to show in full.".to_owned());
    }
    None
}

impl ApprovalRequest {
    fn missing_required_fields_reason(&self) -> Option<String> {
        if self.action.trim().is_empty() {
            return Some("The action description is empty.".to_owned());
        }
        if self.changes_files && self.files.is_empty() {
            return Some("No target files are listed for this file change.".to_owned());
        }
        if self.files.iter().any(|path| path.trim().is_empty()) {
            return Some("A file path is empty.".to_owned());
        }
        if self
            .arguments
            .iter()
            .any(|(name, _)| name.trim().is_empty())
        {
            return Some("An argument name is empty.".to_owned());
        }
        None
    }

    fn diff_unshowable_reason(&self) -> Option<String> {
        match &self.diff {
            DiffContent::None if self.changes_files => {
                Some("No diff is available for this file change.".to_owned())
            }
            DiffContent::Unavailable { reason } => {
                Some(non_empty_or(reason, "The full diff could not be shown."))
            }
            DiffContent::Text { before, after } => diff_too_large_reason(before, after),
            DiffContent::None => None,
        }
    }

    fn field_too_long_reason(&self) -> Option<String> {
        if self.action.len() > MAX_FIELD_BYTES {
            return Some("The action description is too long to show in full.".to_owned());
        }
        if self.files.iter().any(|path| path.len() > MAX_FIELD_BYTES) {
            return Some("A file path is too long to show in full.".to_owned());
        }
        let arg_too_long = self
            .arguments
            .iter()
            .any(|(k, v)| k.len() > MAX_FIELD_BYTES || v.len() > MAX_FIELD_BYTES);
        if arg_too_long {
            return Some("An argument is too long to show in full.".to_owned());
        }
        None
    }

    /// Returns the reason why full content cannot be shown, if any.
    pub fn unshowable_reason(&self) -> Option<String> {
        if let Some(reason) = &self.incomplete_reason {
            return Some(non_empty_or(
                reason,
                "Some content could not be shown in full.",
            ));
        }
        if let Some(reason) = self.missing_required_fields_reason() {
            return Some(reason);
        }
        if let Some(reason) = self.diff_unshowable_reason() {
            return Some(reason);
        }
        self.field_too_long_reason()
    }

    /// True when the single-action Allow button should be enabled.
    pub fn allow_enabled(&self) -> bool {
        self.state == ApprovalState::Pending
            && self.risk.can_ever_be_allowed()
            && self.unshowable_reason().is_none()
    }

    /// True when the card should render "Allow edits for this session".
    pub fn shows_session_button(&self) -> bool {
        self.risk.allows_session_grant()
    }

    /// True when "Allow edits for this session" should be enabled.
    pub fn session_allow_enabled(&self) -> bool {
        self.allow_enabled() && self.risk.allows_session_grant()
    }
}

/// One entry rendered inside the agent panel when not empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentEntry {
    ToolCall(ToolCallItem),
    Approval(ApprovalRequest),
}

/// Data state displayed by the agent panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentPanelState {
    Empty,
    Filled(Vec<AgentEntry>),
}

/// Event emitted by a `ToolCallRow`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolCallRowEvent {
    ToggleExpanded {
        id: String,
    },
    /// The user pressed "Undo edit" on this row. Path and digest are the offer's.
    UndoRequested {
        id: String,
        path: String,
        after_digest: String,
    },
}

/// Event emitted by an `ApprovalCard`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalCardEvent {
    Decision {
        id: String,
        decision: ApprovalDecision,
    },
    /// The user pressed "Undo edit" on an allowed card. `id` is the edit's tool row.
    Undo {
        id: String,
        path: String,
        after_digest: String,
    },
}
/// Event emitted by the agent panel for child interactions, input actions, and mode changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentPanelEvent {
    ToggleToolCall {
        id: String,
    },
    /// The user asked to undo the newest agent edit. The app runs `edit.undo` as the user.
    UndoEdit {
        id: String,
        path: String,
        after_digest: String,
    },
    ApprovalAction {
        id: String,
        decision: ApprovalDecision,
    },
    /// The user answered a question card. The answer is conversation text only.
    QuestionAnswered {
        id: String,
        answer: crate::components::question_model::QuestionAnswer,
    },
    /// The user approved a plan card (`approved`), or chose to keep planning on it.
    PlanAnswered {
        id: String,
        approved: bool,
    },
    SendMessage {
        text: String,
    },
    StopTurn,
    /// The user asked to send the last message again after a failed turn.
    Retry,
    /// The user asked for an empty conversation.
    NewChat,
    ModeChanged {
        mode: PermissionMode,
    },
    RemoveSessionAllowance {
        key: &'static str,
    },
    RuleChanged {
        action: String,
        rule: Option<&'static str>,
    },
    /// The user picked a thinking effort. It applies from the next turn.
    ThinkingEffortChanged {
        effort: crate::components::thinking_effort::ThinkingEffort,
    },
}
